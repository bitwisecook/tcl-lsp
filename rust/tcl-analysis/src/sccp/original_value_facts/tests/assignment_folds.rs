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

//! Folding an assigned value word: literals, variable references, pure command substitutions and quoted or braced `expr`.

use super::*;

#[test]
fn evaluate_def_assign_value_plain_literal() {
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "x", "hello", 1);
    assert_eq!(
        evaluate_fixture_def(
            &stmt,
            &HashMap::new(),
            &ssa,
            FoldPolicy::default(),
            tcl_lexer::LexerConfig::default()
        ),
        LatticeValue::Const(ConstValue::String("hello".into()))
    );
}

#[test]
fn evaluate_def_assign_value_integer_literal() {
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "x", "42", 1);
    assert_eq!(
        evaluate_fixture_def(
            &stmt,
            &HashMap::new(),
            &ssa,
            FoldPolicy::default(),
            tcl_lexer::LexerConfig::default()
        ),
        LatticeValue::Const(ConstValue::int(42))
    );
}

#[test]
fn evaluate_def_assign_value_resolves_var_ref() {
    let mut ssa = bare_ssa();
    let mut stmt = assign_value_stmt(&mut ssa, "y", "$x", 1);
    let x = ssa.intern_var("x");
    stmt.uses.insert(x, 1);
    let mut values = HashMap::new();
    values.insert((x, 1), LatticeValue::Const(ConstValue::int(7)));
    assert_eq!(
        evaluate_fixture_def(
            &stmt,
            &values,
            &ssa,
            FoldPolicy::default(),
            tcl_lexer::LexerConfig::default()
        ),
        LatticeValue::Const(ConstValue::int(7))
    );
}

#[test]
fn quoted_expr_with_string_var_does_not_fold() {
    // `set r [expr "$a == $b"]` with a="alpha", b="beta": Tcl substitutes
    // the values textually before parsing, so `expr "alpha == beta"`
    // errors (`invalid bareword`). The fold must bail rather than treat
    // the strings as operands and return 0.
    let mut ssa = bare_ssa();
    let mut stmt = assign_value_stmt(&mut ssa, "r", "[expr \"$a == $b\"]", 1);
    let a = ssa.intern_var("a");
    let b = ssa.intern_var("b");
    stmt.uses.insert(a, 1);
    stmt.uses.insert(b, 1);
    let mut values = HashMap::new();
    values.insert(
        (a, 1),
        LatticeValue::Const(ConstValue::String("alpha".into())),
    );
    values.insert(
        (b, 1),
        LatticeValue::Const(ConstValue::String("beta".into())),
    );
    assert_eq!(
        evaluate_fixture_def(
            &stmt,
            &values,
            &ssa,
            FoldPolicy::default(),
            tcl_lexer::LexerConfig::default()
        ),
        LatticeValue::Overdefined
    );
}

#[test]
fn evaluate_def_assign_value_unknown_cmd_widens() {
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "x", "[nonexistent_fold args]", 1);
    assert_eq!(
        evaluate_fixture_def(
            &stmt,
            &HashMap::new(),
            &ssa,
            FoldPolicy::default(),
            tcl_lexer::LexerConfig::default()
        ),
        LatticeValue::Overdefined
    );
}

#[test]
fn split_head_basic() {
    assert_eq!(split_head("cmd arg1 arg2"), ("cmd", Some("arg1 arg2")));
    assert_eq!(split_head("  cmd"), ("cmd", None));
    assert_eq!(split_head(""), ("", None));
}

#[test]
fn strip_one_level_braces_and_quotes() {
    assert_eq!(strip_one_level("{abc}"), "abc");
    assert_eq!(strip_one_level("\"abc\""), "abc");
    assert_eq!(strip_one_level("bare"), "bare");
    assert_eq!(strip_one_level("{}"), "");
}

#[test]
fn parse_literal_value_prefers_int() {
    assert_eq!(parse_literal_value("42"), ConstValue::int(42));
    assert_eq!(parse_literal_value("-5"), ConstValue::int(-5));
    assert_eq!(parse_literal_value("0"), ConstValue::int(0));
    assert_eq!(
        parse_literal_value("hello"),
        ConstValue::String("hello".into())
    );
    // Leading-zero and non-canonical integer forms do not round-trip, so
    // they stay strings (lets SCCP apply the per-dialect leading-zero rule).
    assert_eq!(parse_literal_value("08"), ConstValue::String("08".into()));
    assert_eq!(parse_literal_value("010"), ConstValue::String("010".into()));
    assert_eq!(parse_literal_value("+5"), ConstValue::String("+5".into()));
    assert_eq!(parse_literal_value("-0"), ConstValue::String("-0".into()));
}
