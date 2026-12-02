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

use tcl_registry::TclType;
use tcl_registry::conditional_expression::{
    ConditionalExpressionEvaluation, ConditionalExpressionPoolState,
};
use tcl_syntax::expr::parser::{ExprParseContext, NativeExprSyntax};

fn context(profile: &str) -> ExprParseContext {
    ExprParseContext::for_profile(
        tcl_registry::model::ingress::static_context_for(profile)
            .commands()
            .profile()
            .unwrap(),
    )
}

#[test]
fn conditional_expression_numeric_pool_and_operand_normalisation_are_distinct() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let parser = context(profile);
        let literal = ConditionalExpressionEvaluation::prepare("3.5", &parser).unwrap();
        assert_eq!(
            literal.normal_result_representation(
                ConditionalExpressionPoolState::InitialAuthoredPool,
                |_| { None }
            ),
            Some(TclType::Double)
        );
        let pooled = ConditionalExpressionEvaluation::prepare("7 << 1", &parser).unwrap();
        assert_eq!(
            pooled.normal_result_representation(
                ConditionalExpressionPoolState::InitialAuthoredPool,
                |_| None
            ),
            Some(TclType::Int)
        );
        assert_eq!(
            pooled.normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| {
                None
            }),
            (profile == "tcl8.4").then_some(TclType::Int)
        );
        let variable = ConditionalExpressionEvaluation::prepare("$view", &parser).unwrap();
        assert_eq!(
            variable.normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| {
                Some(TclType::Double)
            }),
            Some(TclType::Double)
        );
        assert!(
            variable
                .normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| None)
                .is_none()
        );
    }
}

/// A comparison, membership test, short-circuit operator and `!` give 0
/// or 1 in every release that parses them. tclsh 8.6.18 and 9.0.4, with
/// `set a 1; set b 0`: `expr {$a < $b}` is 0, `expr {$a || $b}` is 1,
/// `expr {!$a}` is 0, `expr {$a in $b}` is 0, `expr {($a<$b)+1}` is 1 and
/// `expr {$a ? ($a>0) : ($b<0)}` is 1. 8.4 pushes `Tcl_NewLongObj(iResult)`
/// for a comparison and the literal `0`/`1` for `&&`/`||`
/// (`tclExecute.c`, `CompileLandOrLorExpr`).
#[test]
fn conditional_expression_truth_operators_give_a_boolean_in_every_release() {
    crate::install_surfaces();
    let result = |profile: &str, source: &str| {
        ConditionalExpressionEvaluation::prepare(source, &context(profile)).map(|evaluation| {
            evaluation.normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| {
                Some(TclType::Int)
            })
        })
    };
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [
            "$a < $b",
            "$a <= $b",
            "$a > $b",
            "$a >= $b",
            "$a == $b",
            "$a != $b",
            "$a eq $b",
            "$a ne $b",
            "$a && $b",
            "$a || $b",
            "!$a",
            "$a < $b == $a > $b",
            "$c ? ($a > 0) : ($b < 0)",
        ] {
            assert_eq!(
                result(profile, source),
                Some(Some(TclType::Boolean)),
                "{profile}: {source}"
            );
        }
        for (source, expected) in [
            ("($a < $b) + 1", TclType::Int),
            ("-($a < $b)", TclType::Int),
            ("$c ? $a : $b", TclType::Int),
            ("$c ? 1.0 : 2.0", TclType::Double),
            ("$c ? $a : 2.0", TclType::Numeric),
        ] {
            assert_eq!(
                result(profile, source),
                Some(Some(expected)),
                "{profile}: {source}"
            );
        }
        // One arm a truth value and the other a number: neither category.
        assert_eq!(
            result(profile, "$c ? ($a < $b) : 2.5"),
            Some(None),
            "{profile}"
        );
        // `in`/`ni` arrive in 8.5 and the string orderings in 9.0.
        let membership = profile != "tcl8.4";
        let ordering = matches!(profile, "tcl9.0" | "tcl9.1");
        for (source, parses) in [
            ("$a in $b", membership),
            ("$a ni $b", membership),
            ("$a lt $b", ordering),
            ("$a ge $b", ordering),
        ] {
            assert_eq!(
                result(profile, source),
                parses.then_some(Some(TclType::Boolean)),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn conditional_expression_integer_power_and_modulo_follow_normal_native_paths() {
    crate::install_surfaces();
    for profile in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let parser = context(profile);
        for source in [
            "$base ** $exponent",
            "$base % $exponent",
            "$base / $exponent",
        ] {
            let evaluation = ConditionalExpressionEvaluation::prepare(source, &parser).unwrap();
            assert_eq!(
                evaluation
                    .normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| {
                        Some(TclType::Int)
                    },),
                Some(TclType::Int),
                "{profile}: {source}"
            );
        }
        let evaluation =
            ConditionalExpressionEvaluation::prepare("$floating % 3", &parser).unwrap();
        assert!(
            evaluation
                .normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| Some(
                    TclType::Double
                ),)
                .is_none()
        );
        let evaluation =
            ConditionalExpressionEvaluation::prepare("$floating / 3", &parser).unwrap();
        assert_eq!(
            evaluation
                .normal_result_representation(ConditionalExpressionPoolState::Unknown, |_| {
                    Some(TclType::Double)
                },),
            Some(TclType::Double)
        );
    }
    assert!(ConditionalExpressionEvaluation::prepare("2 ** -1", &context("tcl8.4")).is_none());
}

#[test]
fn conditional_numeric_reentry_preserves_only_fresh_arithmetic_results() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let parser = context(profile);
        let outer = ConditionalExpressionEvaluation::prepare("[expr {$x * 2}]", &parser).unwrap();
        let inner = ConditionalExpressionEvaluation::prepare("$x * 2", &parser).unwrap();
        assert_eq!(
            outer.numeric_reentry_is_idempotent(&inner),
            profile != "jim"
        );
        for expression in ["$x", "1 + 2", "abs($x)", "$x + [side_effect]", "$x < 2"] {
            let inner = ConditionalExpressionEvaluation::prepare(expression, &parser).unwrap();
            let expected = profile == "tcl8.4" && expression == "1 + 2";
            assert_eq!(
                outer.numeric_reentry_is_idempotent(&inner),
                expected,
                "{profile}: {expression}"
            );
        }
        let other = ConditionalExpressionEvaluation::prepare("$x * 2", &context("tcl9.1")).unwrap();
        assert_eq!(
            outer.numeric_reentry_is_idempotent(&other),
            profile == "tcl9.1"
        );
    }
}

#[test]
fn conditional_expression_calls_and_unknown_dialects_supply_no_header() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let parser = context(profile);
        for source in ["sqrt(4)", "[producer]", "1 ? [producer] : 2"] {
            let evaluation = ConditionalExpressionEvaluation::prepare(source, &parser).unwrap();
            assert!(
                evaluation
                    .normal_result_representation(
                        ConditionalExpressionPoolState::InitialAuthoredPool,
                        |_| None
                    )
                    .is_none()
            );
        }
    }
    let mut parser = context("tcl9.0");
    parser.native_syntax = NativeExprSyntax::Unknown;
    assert!(ConditionalExpressionEvaluation::prepare("1+2", &parser).is_none());
}
