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
use crate::runtime_expr_validation::{ExpressionPreparationProof, prepare_expression_witness};
use tcl_native_model::InvocationDialect;
use tcl_syntax::expr::parser::ExprParseContext;

const PROFILES: [&str; 5] = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];
const VERSIONS: [TclVersion; 5] = [
    TclVersion::V8_4,
    TclVersion::V8_5,
    TclVersion::V8_6,
    TclVersion::V9_0,
    TclVersion::V9_1,
];
const FIXTURES: [&str; 5] = [
    include_str!("../../../tcl-syntax/tests/data/native_numeric_operand_conversions/8.4.20.txt"),
    include_str!("../../../tcl-syntax/tests/data/native_numeric_operand_conversions/8.5.19.txt"),
    include_str!("../../../tcl-syntax/tests/data/native_numeric_operand_conversions/8.6.18.txt"),
    include_str!("../../../tcl-syntax/tests/data/native_numeric_operand_conversions/9.0.4.txt"),
    include_str!("../../../tcl-syntax/tests/data/native_numeric_operand_conversions/9.1.0.txt"),
];

fn witness(profile: &str, source: &str) -> PreparedExpressionWitness {
    let profile_spec = crate::model::ingress::resolve_known_environment(profile)
        .unwrap()
        .unit_profile();
    let syntax = ExprParseContext::for_profile(profile_spec);
    let ExpressionPreparationProof::Prepared(witness) =
        prepare_expression_witness(source, &syntax, None)
    else {
        panic!("prepared {profile}: {source}");
    };
    *witness
}
fn field<'a>(line: &'a str, name: &str) -> &'a str {
    line.split_ascii_whitespace()
        .find_map(|part| {
            let (key, value) = part.split_once('=')?;
            (key == name).then_some(value)
        })
        .unwrap()
}

#[test]
fn expression_conversion_requires_the_actual_integer_numeric_branch() {
    for profile in PROFILES {
        let prepared = witness(profile, "$i < 3");
        let ExprNode::Binary { left, .. } = prepared.tree() else {
            panic!("comparison");
        };
        let production = prepared.integer_operand_conversion(left);
        assert_eq!(production.is_some(), profile != "tcl8.4", "{profile}");
        if let Some(production) = production {
            assert_eq!(production.category(), TclType::Numeric);
            assert!(!production.normalises_original_string());
            for (class, category) in [
                (NativeNumericOperandClass::String, TclType::Int),
                (NativeNumericOperandClass::List, TclType::Int),
                (NativeNumericOperandClass::ByteArray, TclType::Int),
                (NativeNumericOperandClass::Integer, TclType::Int),
                (NativeNumericOperandClass::Double, TclType::Double),
                (NativeNumericOperandClass::Dict, TclType::Numeric),
                (NativeNumericOperandClass::Numeric, TclType::Numeric),
                (NativeNumericOperandClass::Unknown, TclType::Numeric),
            ] {
                let refined = production.with_original_cache_class(class);
                assert_eq!(refined.category(), category, "{profile}: {class:?}");
                assert!(!refined.normalises_original_string());
            }
        }
        assert!(
            prepared
                .integer_operand_conversion(prepared.tree())
                .is_none()
        );
    }
}

/// tclsh 8.5 to 9.1 leave `$i` an integer after each of the first group and
/// untouched after the second.
#[test]
fn the_operators_every_normal_evaluation_reaches_are_listed() {
    let reached = |source: &str| -> Vec<(usize, bool)> {
        witness("tcl8.6", source)
            .reached_numeric_operands()
            .iter()
            .map(|operator| {
                let variables = operator
                    .operands
                    .iter()
                    .filter(|operand| matches!(operand, ExprNode::Var { .. }));
                (variables.count(), operator.has_string_fallback)
            })
            .collect()
    };
    for source in ["$i + 3", "$i ** 3", "$i << 3", "$i | 3", "-$i", "~$i"] {
        assert_eq!(reached(source), [(1, false)], "{source}");
    }
    for source in ["$i == 3", "$i != 3", "$i <= 3"] {
        assert_eq!(reached(source), [(1, true)], "{source}");
    }
    assert_eq!(reached("($i + $j) * 3"), [(0, false), (2, false)]);
    assert_eq!(reached("($i < 3) + 1"), [(0, false), (1, true)]);
    for source in ["$i eq 3", "$i in {3}", "$c && $i + 3", "$c ? $i + 3 : 4"] {
        assert_eq!(reached(source), [], "{source}");
    }
}

#[test]
fn native_operand_cache_fixtures_preserve_original_object_and_fallback_distinctions() {
    let mut count = 0;
    for (profile, fixture) in PROFILES.iter().zip(FIXTURES) {
        for line in fixture.lines() {
            let mode = field(line, "mode");
            let case = field(line, "case");
            let integer_only = matches!(case, "0" | "1" | "2" | "4");
            if mode == "3" {
                assert_eq!(field(line, "cache"), "list", "{profile}: {line}");
            } else if mode == "4" && field(line, "code") == "0" && integer_only {
                assert_eq!(field(line, "cache"), "double", "{profile}: {line}");
            } else if matches!(mode, "0" | "1" | "2") && field(line, "code") == "0" && integer_only
            {
                if mode == "0" && *profile == "tcl8.4" && case == "4" {
                    assert_eq!(field(line, "cache"), "string");
                } else {
                    assert!(
                        matches!(field(line, "cache"), "int" | "wideInt" | "bignum"),
                        "{profile}: {line}"
                    );
                }
            }
            count += 1;
        }
    }
    assert_eq!(count, 210);
}

#[test]
fn native_get_number_original_cache_matrix_preserves_double_and_string_fallback() {
    let fixtures = [
        include_str!(
            "../../../tcl-syntax/tests/data/native_numeric_operand_conversions/original-class-8.4.20.txt"
        ),
        include_str!(
            "../../../tcl-syntax/tests/data/native_numeric_operand_conversions/original-class-8.5.19.txt"
        ),
        include_str!(
            "../../../tcl-syntax/tests/data/native_numeric_operand_conversions/original-class-8.6.18.txt"
        ),
        include_str!(
            "../../../tcl-syntax/tests/data/native_numeric_operand_conversions/original-class-9.0.4.txt"
        ),
        include_str!(
            "../../../tcl-syntax/tests/data/native_numeric_operand_conversions/original-class-9.1.0.txt"
        ),
    ];
    let mut count = 0;
    for (profile, fixture) in PROFILES.iter().zip(fixtures) {
        for line in fixture.lines() {
            assert_eq!(field(line, "code"), "0", "{profile}: {line}");
            match field(line, "mode") {
                "0" | "2" | "3" => {
                    assert_eq!(field(line, "after"), "int", "{profile}: {line}");
                }
                "1" => {
                    assert!(matches!(field(line, "after"), "int" | "wideInt"));
                }
                "4" => {
                    assert_eq!(field(line, "before"), field(line, "after"));
                    assert_eq!(
                        field(line, "after"),
                        if *profile == "tcl8.4" { "list" } else { "dict" }
                    );
                }
                "5" => assert_eq!(field(line, "after"), "double"),
                _ => panic!("unexpected fixture: {line}"),
            }
            count += 1;
        }
    }
    assert_eq!(count, 30);
}

#[test]
fn stock_integer_contents_recipe_matches_public_object_lineages() {
    let rows = [
        include_str!("../../tests/data/native_stock_integer_lineage/8.4.tsv"),
        include_str!("../../tests/data/native_stock_integer_lineage/8.5.tsv"),
        include_str!("../../tests/data/native_stock_integer_lineage/8.6.tsv"),
        include_str!("../../tests/data/native_stock_integer_lineage/9.0.tsv"),
        include_str!("../../tests/data/native_stock_integer_lineage/9.1.tsv"),
    ];
    for (version, rows) in VERSIONS.into_iter().zip(rows) {
        assert_eq!(rows.lines().count(), 24);
        let recipe =
            NativeStockIntegerContentsProtocol::select(InvocationDialect::for_version(version));
        assert_eq!(recipe.is_some(), version != TclVersion::V8_4);
        let Some(recipe) = recipe else {
            continue;
        };
        for value in ["0", "1", "-0", "18446744073709551616"] {
            assert!(recipe.accepts_integer_contents(value));
        }
        for value in ["1.0", "Inf", "NaN", "1\0tail", "abc"] {
            assert!(!recipe.accepts_integer_contents(value));
        }
        for row in rows.lines().filter(|row| row.starts_with("raw")) {
            assert!(
                tcl_test_support::fixture::tsv_fields(row).any(|field| field == "code=0"),
                "{version:?}: {row}"
            );
        }
        let constructor = rows
            .lines()
            .find(|row| row.starts_with("double1-constructor\tincr\t"))
            .unwrap();
        assert!(constructor.contains("\tbefore:double:0:"));
        assert!(constructor.contains("\tcode=1\t"));
        assert!(constructor.ends_with("312e3022"));
    }
    let jim = InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
        tcl_dialect::model::Release::JIM_0_84,
    ));
    assert!(NativeStockIntegerContentsProtocol::select(jim).is_none());
}
