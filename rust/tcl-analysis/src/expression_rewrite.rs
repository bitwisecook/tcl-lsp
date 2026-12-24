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

//! Execution equivalence for proposed expression rewrites, before substitution.

use tcl_binding::math_function_binding::ExpressionMathBindings;
use tcl_binding::native_numeric::SourceOperandProofs;
use tcl_expr::ast::ExprNode;
use tcl_values::expr::{Env, EnvValue, FoldPolicy, analyse_tcl_expr_with_retained_operands};

/// Why mathematical simplification cannot establish executable equivalence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionRewriteDecline {
    /// Original source preparation or selected grammar is not proved.
    PreparationUnknown,
    /// The original or proposed normal result is unresolved.
    ValueUnknown,
    /// A reached retained object conversion must remain executed.
    RetainedObjectCoercion,
    /// Native selected-object/string result identity or spelling must remain.
    NativeResultDependency,
    /// A produced numeric result would become a selected or literal object.
    NativeResultAllocation,
    /// The normal values differ under the selected native semantics.
    ValueChanged,
}

/// Compare native result protocols independently of their mathematical values.
/// `None` represents a contents-only replacement: a pooled literal in place of
/// the original result object. That is admitted where C pools the result
/// itself, or where the selected operator always yields an integer, whose
/// canonical spelling leaves only object identity and representation changed.
/// Keeping an expression requires the same selected result instruction family;
/// operand, error and value equivalence remain separate obligations.
pub fn expression_result_protocol_equivalence(
    original: &tcl_registry::runtime_expr_validation::PreparedExpressionWitness,
    replacement: Option<&tcl_registry::runtime_expr_validation::PreparedExpressionWitness>,
) -> Result<(), ExpressionRewriteDecline> {
    use tcl_registry::runtime_expr_validation::NativeExpressionResultRecipe as Recipe;
    let recipe = original.numeric_result_recipe();
    if recipe == Recipe::Unknown {
        return Err(ExpressionRewriteDecline::PreparationUnknown);
    }
    let equivalent = match replacement {
        Some(replacement) => replacement.numeric_result_recipe() == recipe,
        None => match recipe {
            Recipe::PooledValue => true,
            Recipe::NumericOperation => original
                .normal_numeric_result_production()
                .is_some_and(|production| production.result_type() == tcl_registry::TclType::Int),
            Recipe::NormalizeOperand | Recipe::Unknown => false,
        },
    };
    if equivalent {
        Ok(())
    } else {
        Err(ExpressionRewriteDecline::NativeResultAllocation)
    }
}

/// A contents-only replacement for an evaluated normal result. Beyond
/// [`expression_result_protocol_equivalence`], an arithmetic operator whose
/// evaluated result is an integer is admitted: C then produces an integer
/// object with the same canonical spelling. A double keeps its operation,
/// since its spelling follows `tcl_precision` when its string is generated;
/// comparison and logical results, operand normalisation and unknown
/// recipes keep theirs too.
pub fn contents_only_result_equivalence(
    original: &tcl_registry::runtime_expr_validation::PreparedExpressionWitness,
    value: &tcl_values::expr::TclValue,
) -> Result<(), ExpressionRewriteDecline> {
    use tcl_registry::runtime_expr_validation::NativeExpressionResultRecipe as Recipe;
    use tcl_values::expr::TclValue;
    match expression_result_protocol_equivalence(original, None) {
        Err(ExpressionRewriteDecline::NativeResultAllocation)
            if original.numeric_result_recipe() == Recipe::NumericOperation
                && original.normal_numeric_result_production().is_some()
                && matches!(value, TclValue::Int(_) | TclValue::Big(_)) =>
        {
            Ok(())
        }
        result => result,
    }
}

/// Prove equivalence without treating newly substituted literals as fresh
/// original execution operands. `original` must be the retained original AST.
/// Mathematical type/value facts do not establish actual operand-object proof.
/// Missing partial-effect equivalence is a typed decline, not an erasure licence.
pub fn expression_rewrite_equivalence(
    original: &ExprNode,
    proposed: &str,
    environment: &Env,
    policy: FoldPolicy,
    bindings: Option<ExpressionMathBindings<'_>>,
    operands: Option<&SourceOperandProofs>,
) -> Result<(), ExpressionRewriteDecline> {
    use ExpressionRewriteDecline as Decline;
    use tcl_registry::runtime_expr_validation::{
        ExpressionPreparationProof, prepare_expression_witness,
    };
    let no_operands = SourceOperandProofs::new();
    let operands = operands.unwrap_or(&no_operands);
    let context = policy
        .preparation_context()
        .ok_or(Decline::PreparationUnknown)?;
    let preparation = bindings.and_then(|bindings| bindings.preparation_for_context(&context));
    if bindings.is_some_and(|bindings| bindings.is_positioned()) && preparation.is_none() {
        return Err(Decline::PreparationUnknown);
    }
    let original = preparation.map_or(original, |preparation| preparation.witness.tree());
    let before = analyse_tcl_expr_with_retained_operands(
        original,
        environment,
        policy,
        &|function, start| {
            let call = bindings?.resolved_call(function, start)?;
            tcl_binding::math_function_binding::native_fold_dependency(call.invocation)?;
            Some(call.target())
        },
        operands,
    )
    .ok_or(Decline::ValueUnknown)?;
    if !before.coercions.is_empty() {
        return Err(Decline::RetainedObjectCoercion);
    }
    if before.result_dependency.is_some() {
        return Err(Decline::NativeResultDependency);
    }
    let ExpressionPreparationProof::Prepared(proposed) = prepare_expression_witness(
        proposed,
        &context,
        preparation.and_then(|preparation| preparation.witness.fixed_functions()),
    ) else {
        return Err(Decline::PreparationUnknown);
    };
    if let Some(original) = preparation {
        expression_result_protocol_equivalence(&original.witness, Some(&proposed))?;
    }
    if contains_retained_operand(original)
        && numeric_result_operation(original)
        && !numeric_result_operation(proposed.tree())
    {
        // An already numeric input closes its conversion obligation, but the
        // arithmetic result still has its own object. Selecting the input or
        // a pooled literal can introduce sharing observed by later coercions.
        return Err(Decline::NativeResultAllocation);
    }
    // Rendered proposed text has no original implicit-call site mapping. It
    // cannot inherit the original tree's function proof by coincident offsets.
    let after = analyse_tcl_expr_with_retained_operands(
        proposed.tree(),
        environment,
        policy,
        &|_, _| None,
        operands,
    )
    .ok_or(Decline::ValueUnknown)?;
    if !after.coercions.is_empty() {
        return Err(Decline::RetainedObjectCoercion);
    }
    if after.result_dependency.is_some() {
        return Err(Decline::NativeResultDependency);
    }
    (tcl_binding::native_numeric::SourceNativeNumber::from_value(&before.value)
        == tcl_binding::native_numeric::SourceNativeNumber::from_value(&after.value))
    .then_some(())
    .ok_or(Decline::ValueChanged)
}

/// Whether `proposed` is `original` with some variable operands written as the
/// constants they hold. The other operands, the operators and the order they
/// run in stay, so the value, the errors and the result's protocol do too.
#[must_use]
pub fn writes_constant_operands(
    original: &ExprNode,
    proposed: &str,
    environment: &Env,
    policy: FoldPolicy,
) -> bool {
    use tcl_registry::runtime_expr_validation::{
        ExpressionPreparationProof, prepare_expression_witness,
    };
    let Some(context) = policy.preparation_context() else {
        return false;
    };
    let ExpressionPreparationProof::Prepared(proposed) =
        prepare_expression_witness(proposed, &context, None)
    else {
        return false;
    };
    // A lone operand is the result itself, which keeps its own object.
    !matches!(original, ExprNode::Var { .. })
        && same_operation_with_constants(original, proposed.tree(), environment)
}

fn same_operation_with_constants(before: &ExprNode, after: &ExprNode, environment: &Env) -> bool {
    let same = |before, after| same_operation_with_constants(before, after, environment);
    match (before, after) {
        (ExprNode::Var { text: before, .. }, ExprNode::Var { text: after, .. })
        | (ExprNode::Literal { text: before, .. }, ExprNode::Literal { text: after, .. })
        | (ExprNode::String { text: before, .. }, ExprNode::String { text: after, .. })
        | (ExprNode::Command { text: before, .. }, ExprNode::Command { text: after, .. }) => {
            before == after
        }
        (ExprNode::Var { name, .. }, constant) => {
            let Some(EnvValue::Str(value)) = environment.get(name) else {
                return false;
            };
            constant_operand_text(constant).is_some_and(|text| value.bytes == text)
        }
        (
            ExprNode::Binary { op, left, right },
            ExprNode::Binary {
                op: after_op,
                left: after_left,
                right: after_right,
            },
        ) => op == after_op && same(left, after_left) && same(right, after_right),
        (
            ExprNode::Unary { op, operand },
            ExprNode::Unary {
                op: after_op,
                operand: after_operand,
            },
        ) => op == after_op && same(operand, after_operand),
        (
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            },
            ExprNode::Ternary {
                condition: after_condition,
                true_branch: after_true,
                false_branch: after_false,
            },
        ) => {
            same(condition, after_condition)
                && same(true_branch, after_true)
                && same(false_branch, after_false)
        }
        (
            ExprNode::Call { function, args, .. },
            ExprNode::Call {
                function: after_function,
                args: after_args,
                ..
            },
        ) => {
            function == after_function
                && args.len() == after_args.len()
                && std::iter::zip(args, after_args).all(|(before, after)| same(before, after))
        }
        _ => false,
    }
}

/// The string value of a literal operand: a quoted word without substitutions,
/// or a decimal integer in its canonical spelling.
fn constant_operand_text(operand: &ExprNode) -> Option<String> {
    let canonical = |text: &str| {
        text.parse::<i64>()
            .is_ok_and(|value| value >= 0 && value.to_string() == text)
            .then(|| text.to_owned())
    };
    match operand {
        ExprNode::Literal { text, .. } => canonical(text),
        ExprNode::String { text, .. } => {
            tcl_syntax::expr::fixed_string_operand(text).map(str::to_owned)
        }
        ExprNode::Unary {
            op: tcl_expr::ast::UnaryOp::Neg,
            operand,
        } => match operand.as_ref() {
            ExprNode::Literal { text, .. } if text != "0" => {
                canonical(text).map(|text| format!("-{text}"))
            }
            _ => None,
        },
        _ => None,
    }
}

/// A closed comparison rewrite preserves both original operands and one
/// successful already-numeric read. A fixed nonnumeric literal cannot compare
/// equal to any native numeric value, including infinities or NaN. Both forms
/// preserve current numeric representations under the selected fallback and
/// retain the Boolean result protocol;
/// no representative numeric value or executable constant is manufactured.
pub fn numeric_string_comparison_equivalence(
    proposed: &str,
    policy: FoldPolicy,
    bindings: ExpressionMathBindings<'_>,
    registry: tcl_registry::facts::FactView<'_>,
) -> Result<(), ExpressionRewriteDecline> {
    use tcl_expr::ast::BinOp;
    use tcl_registry::runtime_expr_validation::{
        ExpressionPreparationProof, prepare_expression_witness,
    };
    let context = policy
        .preparation_context()
        .ok_or(ExpressionRewriteDecline::PreparationUnknown)?;
    let original = bindings
        .preparation_for_context(&context)
        .ok_or(ExpressionRewriteDecline::PreparationUnknown)?;
    let ExpressionPreparationProof::Prepared(replacement) =
        prepare_expression_witness(proposed, &context, None)
    else {
        return Err(ExpressionRewriteDecline::PreparationUnknown);
    };
    let (
        ExprNode::Binary { op, left, right },
        ExprNode::Binary {
            op: new_op,
            left: new_left,
            right: new_right,
        },
    ) = (original.witness.tree(), replacement.tree())
    else {
        return Err(ExpressionRewriteDecline::ValueUnknown);
    };
    if !matches!(
        (op, new_op),
        (BinOp::Eq, BinOp::StrEq) | (BinOp::Ne, BinOp::StrNe)
    ) || !same_comparison_operand(left, new_left)
        || !same_comparison_operand(right, new_right)
    {
        return Err(ExpressionRewriteDecline::ValueUnknown);
    }
    if original.witness.equality_fallback_protocol()
        != Some(tcl_registry::runtime_expr_validation::NativeEqualityFallbackProtocol::PreservesNumericRepresentation)
    {
        return Err(ExpressionRewriteDecline::RetainedObjectCoercion);
    }
    let closed = [
        (left.as_ref(), right.as_ref()),
        (right.as_ref(), left.as_ref()),
    ]
    .into_iter()
    .any(|(variable, literal)| {
        comparison_literal_cannot_be_numeric(literal, policy, &context)
            && bindings.source_read_already_numeric(variable, &context, policy, registry)
    });
    if !closed {
        return Err(ExpressionRewriteDecline::RetainedObjectCoercion);
    }
    expression_result_protocol_equivalence(&original.witness, Some(&replacement))
}

fn same_comparison_operand(original: &ExprNode, replacement: &ExprNode) -> bool {
    match (original, replacement) {
        (
            ExprNode::Var { text: original, .. },
            ExprNode::Var {
                text: replacement, ..
            },
        )
        | (
            ExprNode::String { text: original, .. },
            ExprNode::String {
                text: replacement, ..
            },
        ) => original == replacement,
        _ => false,
    }
}

fn comparison_literal_cannot_be_numeric(
    node: &ExprNode,
    policy: FoldPolicy,
    context: &tcl_syntax::expr::parser::ExprParseContext,
) -> bool {
    let ExprNode::String { text, .. } = node else {
        return false;
    };
    let Some(value) = tcl_syntax::expr::fixed_string_operand(text) else {
        return false;
    };
    let Some(numbers) = policy.numbers else {
        return false;
    };
    // Reject prefixes and incomplete numeric-looking words too. Unknown values
    // and backslash/substitution-bearing strings never enter this closed case.
    value.is_ascii()
        && !value.is_empty()
        && !value.starts_with(['+', '-'])
        && !value.bytes().any(|byte| byte.is_ascii_whitespace())
        && tcl_syntax::boolean::parse_boolean_word(value).is_none()
        && tcl_syntax::number::parse_whole_with(
            value,
            tcl_syntax::number::ParseFlags::for_syntax(numbers),
        )
        .is_none()
        && tcl_dialect::scan_expr_number(value.as_bytes(), 0, numbers, context.expr_grammar_base)
            .is_none()
}

fn contains_retained_operand(tree: &ExprNode) -> bool {
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        match node {
            ExprNode::Var { .. } => return true,
            ExprNode::Binary { left, right, .. } => pending.extend([left.as_ref(), right.as_ref()]),
            ExprNode::Unary { operand, .. } => pending.push(operand),
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => pending.extend([
                condition.as_ref(),
                true_branch.as_ref(),
                false_branch.as_ref(),
            ]),
            _ => {}
        }
    }
    false
}

fn numeric_result_operation(tree: &ExprNode) -> bool {
    use tcl_expr::ast::{BinOp, UnaryOp};
    matches!(
        tree,
        ExprNode::Binary {
            op: BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Mod
                | BinOp::Pow
                | BinOp::LShift
                | BinOp::RShift
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor,
            ..
        } | ExprNode::Unary {
            op: UnaryOp::Neg | UnaryOp::BitNot,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_values::expr::{EnvValue, TclValue};

    #[test]
    fn original_object_conversions_survive_constant_and_strength_rewrites() {
        let policy = FoldPolicy::default().with_invocation_dialect(
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6),
        );
        let environment = Env::from([("x".into(), EnvValue::Number(TclValue::Int(3)))]);
        for (original, proposed) in [("$x+0", "3"), ("$x*0", "0"), ("$x**2", "$x*$x")] {
            let original = tcl_expr::expr::parser::parse_expr(original, None);
            assert_eq!(
                expression_rewrite_equivalence(
                    &original,
                    proposed,
                    &environment,
                    policy,
                    None,
                    None,
                ),
                Err(ExpressionRewriteDecline::RetainedObjectCoercion)
            );
        }
        let literal = tcl_expr::expr::parser::parse_expr("2+0", None);
        assert_eq!(
            expression_rewrite_equivalence(&literal, "2", &Env::new(), policy, None, None,),
            Ok(())
        );
        assert_eq!(
            expression_rewrite_equivalence(&literal, "3", &Env::new(), policy, None, None,),
            Err(ExpressionRewriteDecline::ValueChanged)
        );
    }
}
