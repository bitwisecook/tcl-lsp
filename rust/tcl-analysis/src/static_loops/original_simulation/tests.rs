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

use super::*;
use tcl_expr::expr::parser::parse_expr;

use tcl_lexer::Span;

fn sp() -> Span {
    Span::new(0, 0)
}

fn empty_script() -> Script {
    Script::new()
}

fn script_of(stmts: Vec<Statement>) -> Script {
    let mut s = Script::new();
    for st in stmts {
        s.statements.push(st);
    }
    s
}

fn assign_const(name: &str, value: &str) -> Statement {
    Statement::AssignConst {
        span: sp(),
        name: name.into(),
        name_braced: false,
        value: value.into(),
        value_span: None,
    }
}

fn incr(name: &str, amount: Option<&str>) -> Statement {
    Statement::Incr {
        span: sp(),
        name: name.into(),
        name_braced: false,
        amount: amount.map(String::from),
        amount_braced: false,
        safe_on_uninit: false,
    }
}

#[test]
fn positioned_simulation_requires_matching_whole_expression_preparation() {
    use std::sync::Arc;
    use tcl_binding::command_binding::SourceExpressionPreparation;
    use tcl_binding::math_function_binding::ExpressionMathBindings;
    use tcl_names::command::CommandAllocationSite;
    use tcl_names::origin::{ExecutedScriptSource, SourceOriginId};
    use tcl_registry::runtime_expr_validation::{
        ExpressionPreparationProof, prepare_expression_witness,
    };
    let origin = Arc::new(SourceOriginId::authored(&Arc::from("0")));
    let source = ExecutedScriptSource::contiguous(Arc::clone(&origin), "0", 0).unwrap();
    let policy = FoldPolicy::default().with_invocation_dialect(
        tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_1),
    );
    let ExpressionPreparationProof::Prepared(witness) =
        prepare_expression_witness("0", &policy.preparation_context().unwrap(), None)
    else {
        panic!("literal preparation succeeds")
    };
    let preparation = SourceExpressionPreparation {
        namespace_key: tcl_names::namespace::SourceNamespaceKey::authored("::"),
        invocation: CommandAllocationSite {
            source: origin,
            offset: 0,
        },
        source: Arc::new(source.clone()),
        witness: Arc::from(witness),
        script_compilation: None,
        executed_expression: None,
    };
    let expression = parse_expr("0", None);
    let positioned = ExpressionMathBindings::for_origin(&[], Some(&source), Some(0));
    assert_eq!(
        evaluate_expr_with_constants_and_math_bindings(
            &expression,
            &StaticEnv::new(),
            policy,
            Some(positioned),
        ),
        None
    );
    let inventory = [preparation.clone()];
    let positioned = positioned.with_preparations(&inventory);
    let summary = summarise_static_for_selected(
        &empty_script(),
        StaticForCondition {
            source: None,
            purpose: SimulationPurpose::Execution,
            expression: &expression,
            bindings: Some(positioned),
        },
        &empty_script(),
        &empty_script(),
        &StaticEnv::new(),
        10,
        policy,
    )
    .unwrap();
    assert_eq!(summary.required_expression_preparations, vec![preparation]);
    assert_eq!(
        summary.required_math_invocations,
        [] as [tcl_binding::command_binding::SourceMathInvocation; 0]
    );
    let other_engine = FoldPolicy::default().with_invocation_dialect(
        tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4),
    );
    assert_eq!(
        evaluate_expr_with_constants_and_math_bindings(
            &expression,
            &StaticEnv::new(),
            other_engine,
            Some(positioned),
        ),
        None
    );
}

#[test]
fn semantic_loop_values_retain_each_native_conversion() {
    let condition = parse_expr("$i < 10", None);
    let statement = Statement::For {
        span: sp(),
        init: script_of(vec![assign_const("i", "0"), assign_const("j", "0")]),
        init_span: sp(),
        condition,
        condition_span: sp(),
        next: script_of(vec![incr("i", None)]),
        next_span: sp(),
        body: script_of(vec![Statement::If {
            span: sp(),
            clauses: vec![IfClause {
                condition: parse_expr("$i < 5", None),
                condition_span: sp(),
                condition_base: None,
                body: script_of(vec![incr("j", None)]),
                body_span: sp(),
            }],
            else_body: None,
            else_span: None,
        }]),
        body_span: sp(),
        raw_args: Vec::new(),
        raw_tokens: None,
        condition_base: None,
    };
    let policy = FoldPolicy::default().with_invocation_dialect(
        tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_1),
    );
    assert!(
        summarise_for_statement_with_dependencies(&statement, &StaticEnv::new(), 20, policy, None,)
            .is_none()
    );
    let analysis =
        analyse_for_statement_with_dependencies(&statement, &StaticEnv::new(), 20, policy, None)
            .expect("semantic values retain native evaluation");
    assert_eq!(analysis.values.get("i"), Some(&StaticValue::int(10)));
    assert_eq!(analysis.values.get("j"), Some(&StaticValue::int(5)));
    assert_eq!(analysis.increment_obligations.len(), 15);
    assert_eq!(analysis.expression_obligations.len(), 21);
    assert!(
        analysis
            .expression_obligations
            .iter()
            .all(|obligation| !obligation.coercions.is_empty())
    );
    let mut orders: Vec<_> = analysis
        .expression_obligations
        .iter()
        .map(|obligation| obligation.evaluation_order)
        .chain(
            analysis
                .increment_obligations
                .iter()
                .map(|obligation| obligation.evaluation_order),
        )
        .collect();
    orders.sort_unstable();
    assert_eq!(orders, (0..36).collect::<Vec<_>>());
}

#[test]
fn semantic_selected_result_preserves_native_bytes() {
    let policy = FoldPolicy::default().with_invocation_dialect(
        tcl_native_model::InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        )),
    );
    let observations = std::cell::RefCell::new(Vec::new());
    let increments = std::cell::RefCell::new(Vec::new());
    let preparations = std::cell::RefCell::new(Vec::new());
    let dependencies = std::cell::RefCell::new(Vec::new());
    let evaluation_order = std::cell::Cell::new(0);
    let simulation = StaticSimulation {
        source: None,
        policy,
        purpose: SimulationPurpose::Analysis,
        observations: &observations,
        increments: &increments,
        preparations: &preparations,
        dependencies: &dependencies,
        evaluation_order: &evaluation_order,
    };
    let environment = StaticEnv::from([("x".to_owned(), StaticValue::String("003".into()))]);
    let result = simulation
        .evaluate_contents(&parse_expr("$x", None), &environment, None)
        .expect("native selected result is known");
    assert_eq!(result.0, StaticValue::String("003".into()));
    assert_eq!(result.1, Some(3));
    assert!(observations.borrow()[0].result_dependency.is_some());
}

// saturating_f64_to_i64

#[test]
fn saturating_f64_to_i64_in_range_and_saturates() {
    // In-range integral floats convert exactly.
    assert_eq!(saturating_f64_to_i64(0.0), 0);
    assert_eq!(saturating_f64_to_i64(42.0), 42);
    assert_eq!(saturating_f64_to_i64(-42.0), -42);
    // `-0.0` normalises to 0 (tclsh `int(-0.0)` == 0), not "-0".
    assert_eq!(saturating_f64_to_i64(-0.0), 0);
    // Out-of-range magnitudes saturate by sign, as an `as i64` cast
    // does.
    assert_eq!(saturating_f64_to_i64(1e30), i64::MAX);
    assert_eq!(saturating_f64_to_i64(-1e30), i64::MIN);
}

// simple_var_ref

#[test]
fn simple_var_ref_bare_and_braced() {
    assert_eq!(simple_var_ref("$x"), Some("x".into()));
    assert_eq!(simple_var_ref("${x}"), Some("x".into()));
    assert_eq!(simple_var_ref("$foo::bar"), Some("foo::bar".into()));
}

#[test]
fn simple_var_ref_rejects_non_var() {
    assert_eq!(simple_var_ref("hello"), None);
    assert_eq!(simple_var_ref("$x extra"), None);
    assert_eq!(simple_var_ref("$1bad"), None);
}

#[test]
fn evaluate_expr_integer_valued_float() {
    assert_eq!(
        evaluate_expr_with_constants(
            &parse_expr("6.0 / 2", None),
            &StaticEnv::new(),
            FoldPolicy::default()
        ),
        Some(3)
    );
}

#[test]
fn evaluate_expr_fractional_float_none() {
    assert_eq!(
        evaluate_expr_with_constants(
            &parse_expr("1.5", None),
            &StaticEnv::new(),
            FoldPolicy::default()
        ),
        None
    );
}
