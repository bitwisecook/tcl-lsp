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

//! Moved from `tcl-compiler/src/expression_rewrite.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::expression_rewrite::*;
use tcl_compiler::math_function_binding::ExpressionMathBindings;
use tcl_values::expr::TclValue;
use tcl_values::expr::{Env, FoldPolicy};

fn witness(
    version: &str,
    expression: &str,
) -> std::sync::Arc<tcl_registry::runtime_expr_validation::PreparedExpressionWitness> {
    let source = format!("set a 1\nset result [expr {{{expression}}}]");
    let owner = tcl_registry::model::ingress::static_context_for(version);
    let registry = owner.commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        &source,
        registry.facts(),
        false,
        registry.profile().unwrap(),
    );
    let span = unit
        .ir_module
        .top_level
        .statements
        .iter()
        .find_map(|statement| match statement {
            tcl_compiler::command_binding::ir::Statement::AssignExpr { name, span, .. }
                if name == "result" =>
            {
                Some(*span)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("original retained expression {expression}"));
    let bindings = ExpressionMathBindings::for_module_statement(&unit.ir_module, span)
        .unwrap_or_else(|| panic!("whole-expression mapping {expression}"));
    bindings
        .preparation_for_context(
            &FoldPolicy::from_registry(registry.facts())
                .preparation_context()
                .unwrap(),
        )
        .unwrap()
        .witness
        .clone()
}

fn optimised_8_6(source: &str) -> String {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let optimisations = tcl_compiler::optimiser::manager::optimise_with_dialect(
        source,
        registry.facts(),
        Some(profile),
    );
    tcl_compiler::optimiser::manager::apply_optimisations(source, &optimisations)
}

#[test]
fn a_contents_only_replacement_follows_the_result_recipe() {
    crate::install_surfaces();
    for version in ["tcl8.6", "tcl9.0"] {
        // Pooled: C precomputes the constant tree into a literal.
        assert_eq!(
            expression_result_protocol_equivalence(&witness(version, "2 + 2"), None),
            Ok(())
        );
        // Integer-only operators.
        for expression in ["$a % 3", "$a << 1", "$a & 1", "~$a"] {
            assert_eq!(
                expression_result_protocol_equivalence(&witness(version, expression), None),
                Ok(()),
                "{version} {expression}"
            );
        }
        // A numeric or normalised result needs its evaluated value.
        for expression in ["$a + 2", "$a"] {
            assert_eq!(
                expression_result_protocol_equivalence(&witness(version, expression), None),
                Err(ExpressionRewriteDecline::NativeResultAllocation),
                "{version} {expression}"
            );
        }
    }
}

// tclsh 8.6.18 and 9.0.4: `expr {$a + 2}` is 18 for `set a 0x10`, 3 for
// `set a " 1 "` and 3.5 for `set a 1.5`; the operand keeps its string.
#[test]
fn a_converted_operand_admits_an_integer_fold_and_not_a_double() {
    crate::install_surfaces();
    for (source, folded) in [
        ("set a 0x10\nset c [expr {$a + 2}]\nputs $c\n", "18"),
        ("set a \" 1 \"\nset c [expr {$a + 2}]\nputs $c\n", "3"),
    ] {
        let optimised = optimised_8_6(source);
        assert!(
            optimised.contains(&format!("puts {folded}"))
                || optimised.contains(&format!("set c {folded}")),
            "{source:?} -> {optimised:?}"
        );
    }
    let double = optimised_8_6("set a 1.5\nset c [expr {$a + 2}]\nputs $c\n");
    assert!(!double.contains("3.5"), "{double:?}");
    let traced = optimised_8_6(
        "trace add variable a read {apply {args {}}}\nset a 1\nset c [expr {$a + 2}]\nputs $c\n",
    );
    assert!(traced.contains("[expr {$a + 2}]"), "{traced:?}");
}

#[test]
fn a_double_comparison_or_normalised_result_keeps_its_operation() {
    crate::install_surfaces();
    for version in ["tcl8.6", "tcl9.0"] {
        // 8.6: with `tcl_precision 3` set before its string is generated,
        // `expr {$a / 3.0}` reads back as 0.333 and the literal as
        // 0.3333333333333333.
        for (expression, value) in [
            ("$a / 3.0", TclValue::Float(1.0 / 3.0)),
            ("1.0 + $a", TclValue::Float(2.0)),
            ("$a == 1", TclValue::Int(1)),
            ("$a < 2", TclValue::Int(1)),
            ("!$a", TclValue::Int(0)),
            ("$a", TclValue::Int(1)),
        ] {
            assert_eq!(
                contents_only_result_equivalence(&witness(version, expression), &value),
                Err(ExpressionRewriteDecline::NativeResultAllocation),
                "{version} {expression}"
            );
        }
    }
}

#[test]
fn a_pooled_result_cannot_be_replaced_by_numeric_normalisation() {
    crate::install_surfaces();
    let source = "set result [expr {2+2}]";
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = owner.commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        source,
        registry.facts(),
        false,
        registry.profile().unwrap(),
    );
    let statement = &unit.ir_module.top_level.statements[0];
    let tcl_compiler::command_binding::ir::Statement::AssignExpr { expr, span, .. } = statement
    else {
        panic!("original retained expression");
    };
    let bindings = ExpressionMathBindings::for_module_statement(&unit.ir_module, *span).unwrap();
    assert_eq!(
        expression_rewrite_equivalence(
            expr,
            "4",
            &Env::new(),
            FoldPolicy::from_registry(registry.facts()),
            Some(bindings),
            None,
        ),
        Err(ExpressionRewriteDecline::NativeResultAllocation)
    );
}

// tclsh 8.6.18 and 9.0.4, `tcl::unsupported::representation [expr {E}]`
// with `set a 1`: every arithmetic E below is "a int ... no string
// representation"; `$a * 1.0` is a double; `$a == 1` is an int.
#[test]
fn an_integer_arithmetic_result_may_become_its_literal() {
    crate::install_surfaces();
    for version in ["tcl8.6", "tcl9.0"] {
        for (expression, value) in [
            ("$a + 2", TclValue::Int(3)),
            ("$a - 2", TclValue::Int(-1)),
            ("$a * 2", TclValue::Int(2)),
            ("$a / 2", TclValue::Int(0)),
            ("$a ** 2", TclValue::Int(1)),
            ("0x10 + $a", TclValue::Int(17)),
            ("0o10 + $a", TclValue::Int(9)),
            (
                "$a ** 64 + 2 ** 64",
                TclValue::Big(num_bigint::BigInt::from(2u8).pow(64) + 1u8),
            ),
        ] {
            assert_eq!(
                contents_only_result_equivalence(&witness(version, expression), &value),
                Ok(()),
                "{version} {expression}"
            );
        }
    }
}

#[test]
fn native_numeric_inputs_do_not_license_selecting_the_result_object() {
    crate::install_surfaces();
    let source = "set x [expr {4}]; set result [expr {$x + 0}]";
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = owner.commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        source,
        registry.facts(),
        false,
        profile,
    );
    let mut context = tcl_compiler::optimiser::PassContext::new(
        source,
        tcl_compiler::interprocedural::InterproceduralAnalysis::default(),
    );
    context.registry = Some(registry.facts());
    context.dialect = Some(profile);
    context.ir_module = Some(&unit.ir_module);
    let (expression, span) = unit
        .ir_module
        .top_level
        .statements
        .iter()
        .find_map(|statement| match statement {
            tcl_compiler::command_binding::ir::Statement::AssignExpr {
                name, expr, span, ..
            } if name == "result" => Some((expr, *span)),
            _ => None,
        })
        .expect("actual native expression producer");
    let bindings = ExpressionMathBindings::for_module_statement(&unit.ir_module, span)
        .expect("retained whole-expression mapping");
    let actual = context.fold_policy().preparation_context().unwrap();
    assert!(bindings.preparation_for_context(&actual).is_some());
    assert!(
        bindings
            .source_numeric_operands(&actual, registry.facts())
            .is_some(),
        "native numeric operand must survive lowerer source proof retention: {}",
        unit.ir_module
            .top_level
            .statements
            .iter()
            .filter_map(|statement| {
                statement.tokens().map(|tokens| {
                    tokens
                        .facts
                        .variable_accesses
                        .iter()
                        .map(|access| (access.source.span, access.original_spelling.as_str()))
                        .collect::<Vec<_>>()
                })
            })
            .map(|reads| format!("{reads:?}"))
            .collect::<Vec<_>>()
            .join("; ")
    );
    for proposed in ["$x", "4"] {
        assert_eq!(
            context.expression_rewrite_equivalence_at(expression, proposed, &Env::new(), span,),
            Err(ExpressionRewriteDecline::NativeResultAllocation)
        );
    }
}
