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

use tcl_registry::runtime_expr_validation::{
    ExpressionPreparationProof, NativeEqualityFallbackProtocol, NativeExpressionResultRecipe,
    NativeExpressionScriptPreparation, native_expression_constant_pooling,
    prepare_expression_witness, prepare_expression_witness_with_script_compiler,
};
use tcl_runtime_api::native_compilation::{
    NativeInterpreterIdentity, NativeMathFunctionBinding, NativeMathFunctionPrerequisite,
    NativeMathFunctionTable,
};
use tcl_syntax::expr::ExprNode;
use tcl_syntax::expr::parser::ExprParseContext;

#[test]
fn nested_numeric_reentry_preserves_conditional_results_without_totality() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let parser = context(profile);
        let ExpressionPreparationProof::Prepared(outer) =
            prepare_expression_witness_with_script_compiler("[expr {$x+1}]", &parser, None, |_| {
                NativeExpressionScriptPreparation::Compiled
            })
        else {
            panic!("outer {profile}");
        };
        for (source, allowed) in [
            ("$x+1", true),
            ("$x*2", true),
            ("$x", false),
            (r#""$x""#, false),
            ("$x+[other]", false),
            ("sqrt($x)+1", false),
        ] {
            let inner =
                prepare_expression_witness_with_script_compiler(source, &parser, None, |_| {
                    NativeExpressionScriptPreparation::Compiled
                });
            let accepted = match inner {
                ExpressionPreparationProof::Prepared(inner) => {
                    outer.numeric_reentry_is_idempotent(&inner)
                }
                _ => false,
            };
            assert_eq!(accepted, allowed, "{profile}: {source}");
        }
    }
}

fn context(profile: &str) -> ExprParseContext {
    ExprParseContext::for_profile(
        tcl_registry::model::ingress::static_context_for(profile)
            .commands()
            .profile()
            .unwrap(),
    )
}

#[test]
fn increment_operand_normalisation_uses_the_selected_compiler_recipe() {
    crate::install_surfaces();
    for (profile, normalises) in [
        ("tcl8.4", false),
        ("tcl8.5", true),
        ("tcl8.6", true),
        ("tcl9.0", true),
        ("tcl9.1", true),
        ("jim", false),
    ] {
        let ExpressionPreparationProof::Prepared(witness) =
            prepare_expression_witness("${x}+1", &context(profile), None)
        else {
            panic!("actual single-read native preparation: {profile}");
        };
        let schedule = witness
            .increment_expression_schedule()
            .expect("native addition recipe");
        assert_eq!(
            schedule.operand_normalisation(),
            normalises.then_some("${x}"),
            "{profile}"
        );
    }
}

#[test]
fn selected_constant_pooling_and_result_recipes_follow_native_compilers() {
    use NativeExpressionResultRecipe as Recipe;
    crate::install_surfaces();
    for (profile, pooling, arithmetic) in [
        ("tcl8.4", false, Recipe::NumericOperation),
        ("tcl8.5", true, Recipe::PooledValue),
        ("tcl8.6", true, Recipe::PooledValue),
        ("tcl9.0", true, Recipe::PooledValue),
        ("tcl9.1", true, Recipe::PooledValue),
        ("jim", false, Recipe::NumericOperation),
    ] {
        let parser = context(profile);
        assert_eq!(
            native_expression_constant_pooling(parser.native_syntax),
            Some(pooling)
        );
        for (source, expected) in [
            ("3+4", arithmetic),
            ("$x+1", Recipe::NumericOperation),
            (
                "3",
                if profile == "jim" {
                    Recipe::PooledValue
                } else {
                    Recipe::NormalizeOperand
                },
            ),
        ] {
            let ExpressionPreparationProof::Prepared(witness) =
                prepare_expression_witness(source, &parser, None)
            else {
                panic!("closed literal/operator preparation: {profile}");
            };
            assert_eq!(
                witness.numeric_result_recipe(),
                expected,
                "{profile}: {source}"
            );
        }
    }
    assert_eq!(
        native_expression_constant_pooling(tcl_syntax::expr::parser::NativeExprSyntax::Unknown),
        None
    );
}

#[test]
fn normal_numeric_production_excludes_forwarding_and_pooled_boolean_results() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let parser = context(profile);
        for (source, numeric) in [
            ("$x+0", true),
            ("+$x", true),
            ("$x<<1", true),
            ("$x||1", false),
            ("$x==7", false),
            ("!$x", false),
            ("$x", false),
            ("$x?1:2", false),
            (
                "3+4",
                native_expression_constant_pooling(parser.native_syntax) == Some(false),
            ),
        ] {
            let ExpressionPreparationProof::Prepared(witness) =
                prepare_expression_witness(source, &parser, None)
            else {
                panic!("closed native preparation: {profile}: {source}");
            };
            assert_eq!(
                witness.normal_numeric_result_production().is_some(),
                numeric,
                "{profile}: {source}"
            );
            if source == "$x<<1" {
                assert_eq!(
                    witness
                        .normal_numeric_result_production()
                        .unwrap()
                        .result_type(),
                    tcl_registry::TclType::Int,
                    "{profile}: {source}"
                );
            }
        }
    }
}

#[test]
fn result_string_normalisation_is_separate_from_numeric_category() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let parser = context(profile);
        for (source, normalises) in [
            ("$x+0", true),
            ("$x-0", true),
            ("$x*1", true),
            ("$x/1", true),
            ("~$x", true),
            ("+$x", false),
            ("-$x", false),
            ("$x**1", false),
            ("$x%1", false),
            ("$x<<1", false),
        ] {
            if profile == "tcl8.4" && source == "$x**1" {
                let unsupported = prepare_expression_witness(source, &parser, None);
                assert!(
                    !matches!(unsupported, ExpressionPreparationProof::Prepared(_)),
                    "C8.4 exponentiation cannot establish native preparation"
                );
                continue;
            }
            let ExpressionPreparationProof::Prepared(witness) =
                prepare_expression_witness(source, &parser, None)
            else {
                panic!("closed native preparation: {profile}: {source}")
            };
            assert_eq!(
                witness
                    .normal_numeric_result_production()
                    .unwrap()
                    .normalises_result_string(),
                normalises,
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn equality_fallback_keeps_the_selected_cache_obligation() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let ExpressionPreparationProof::Prepared(witness) =
            prepare_expression_witness("$x == \"hello\"", &context(profile), None)
        else {
            panic!("original comparison must prepare");
        };
        assert_eq!(
            witness.equality_fallback_protocol(),
            Some(if profile == "jim" {
                NativeEqualityFallbackProtocol::ConvertsNumericToString
            } else {
                NativeEqualityFallbackProtocol::PreservesNumericRepresentation
            })
        );
    }
}

fn table() -> NativeMathFunctionPrerequisite {
    NativeMathFunctionPrerequisite {
        interpreter: NativeInterpreterIdentity {
            owner: 7,
            interpreter: 2,
        },
        table: NativeMathFunctionTable {
            closed: true,
            generation: 3,
            functions: [("abs", 1), ("pow", 2)]
                .into_iter()
                .enumerate()
                .map(|(index, (name, arity))| NativeMathFunctionBinding {
                    name: name.into(),
                    token: u64::try_from(index).unwrap(),
                    implementation_generation: 1,
                    registry_identity: Some(name.into()),
                    arity: Some(arity),
                })
                .collect(),
        },
    }
}

#[test]
fn skipped_fixed_function_still_requires_expression_entry_validation() {
    crate::install_surfaces();
    let table = table();
    for profile in ["tcl8.4", "jim"] {
        assert!(matches!(
            prepare_expression_witness("0 && future_function(1)", &context(profile), Some(&table)),
            ExpressionPreparationProof::Rejected(_)
        ));
        assert!(matches!(
            prepare_expression_witness("0 && abs(1)", &context(profile), None),
            ExpressionPreparationProof::Unknown
        ));
    }
    assert!(matches!(
        prepare_expression_witness("0 && future_function(1)", &context("tcl8.6"), None),
        ExpressionPreparationProof::Prepared(_)
    ));
}

#[test]
fn prepared_jim_tree_and_table_incarnation_are_retained() {
    crate::install_surfaces();
    let mut table = table();
    let context = context("jim");
    let source = "abs(pow(1),2)";
    let ExpressionPreparationProof::Prepared(witness) =
        prepare_expression_witness(source, &context, Some(&table))
    else {
        panic!("native Jim shared argument stack must prepare");
    };
    let ExprNode::Call { args, .. } = witness.tree() else {
        panic!("outer abs");
    };
    assert_eq!(args.len(), 1);
    assert!(matches!(&args[0], ExprNode::Call { args, .. } if args.len() == 2));
    assert!(witness.applies_to(source, &context, Some(&table)));
    table.table.generation += 1;
    assert!(!witness.applies_to(source, &context, Some(&table)));
    assert!(!witness.applies_to("abs(pow(1,2))", &context, witness.fixed_functions()));
}

#[test]
fn unclosed_native_table_and_nested_compiler_obligations_do_not_prepare() {
    crate::install_surfaces();
    let mut table = table();
    table.table.closed = false;
    assert!(matches!(
        prepare_expression_witness("0 && future_function(1)", &context("jim"), Some(&table)),
        ExpressionPreparationProof::Unknown
    ));
    assert!(matches!(
        prepare_expression_witness("abs([opaque])", &context("tcl8.4"), Some(&table)),
        ExpressionPreparationProof::Unknown
    ));
}
#[test]
fn nested_compiler_visits_require_each_actual_script_closure_in_order() {
    crate::install_surfaces();
    let source = "[first] + [second]";
    let parser = context("tcl8.4");
    let mut visited = Vec::new();
    let proof = prepare_expression_witness_with_script_compiler(source, &parser, None, |span| {
        visited.push(source[span.as_range()].to_owned());
        NativeExpressionScriptPreparation::Compiled
    });
    let ExpressionPreparationProof::Prepared(witness) = proof else {
        panic!("closed compiler visits");
    };
    assert_eq!(visited, ["[first]", "[second]"]);
    assert_eq!(witness.compiled_scripts().len(), 2);
    assert!(!witness.applies_to(source, &parser, None));
    assert!(matches!(
        prepare_expression_witness(source, &parser, None),
        ExpressionPreparationProof::Unknown
    ));
    let mut visited = Vec::new();
    let proof = prepare_expression_witness_with_script_compiler(source, &parser, None, |span| {
        visited.push(span);
        if visited.len() == 1 {
            NativeExpressionScriptPreparation::Compiled
        } else {
            NativeExpressionScriptPreparation::Unknown
        }
    });
    assert_eq!(visited.len(), 2);
    assert!(matches!(proof, ExpressionPreparationProof::Unknown));
}

#[test]
fn nested_visit_closure_does_not_hide_later_fixed_function_rejection() {
    crate::install_surfaces();
    let source = "abs([first],2)";
    let parser = context("tcl8.4");
    let table = table();
    let mut visited = Vec::new();
    let proof =
        prepare_expression_witness_with_script_compiler(source, &parser, Some(&table), |span| {
            visited.push(source[span.as_range()].to_owned());
            NativeExpressionScriptPreparation::Compiled
        });
    assert_eq!(visited, ["[first]"]);
    assert!(matches!(proof, ExpressionPreparationProof::Rejected(_)));
    let mut visited = Vec::new();
    let proof = prepare_expression_witness_with_script_compiler(source, &parser, None, |span| {
        visited.push(span);
        NativeExpressionScriptPreparation::Compiled
    });
    assert_eq!(visited.len(), 0);
    assert!(matches!(proof, ExpressionPreparationProof::Unknown));
}
