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

#[test]
fn measured_bare_matches_tree_evaluation_requires_independent_authored_policy() {
    use tcl_native_model::LogicalExpressionParseProvider;
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(vm.set_native_engine_profile(tcl_vm::test_support::profile("tcl9.0")));
    assert!(vm.eval_expr("\"abcd\" matches \"a*\"").is_err());
    assert!(vm.set_logical_expression_parse_provider(
        LogicalExpressionParseProvider::Tcl84CoreSimulation
    ));
    assert!(vm.set_logical_quote_provider(
        tcl_native_model::LogicalExpressionQuoteProvider::Tcl84CoreSimulation
    ));
    assert!(vm.set_logical_source_word_provider(
        tcl_native_model::LogicalSourceWordProvider::Tcl84CoreSimulation
    ));
    assert!(vm.set_logical_numeric_provider(
        tcl_syntax::logical_numeric_simulation::AuthoredLogicalNumericSimulation::Tcl84Core,
    ));
    for row in include_str!("../../../../tcl-syntax/tests/data/f5-matches-21.1.0.1-0.0.26.tsv")
        .lines()
        .take(6)
    {
        let fields = tcl_test_support::fixture::tsv_fields(row).collect::<Vec<_>>();
        let result = vm.eval_expr(fields[0]);
        if fields[1] == "0" {
            assert_eq!(
                result.unwrap().to_str().as_ref(),
                fields[2],
                "{}",
                fields[0]
            );
        } else {
            assert_eq!(
                result.unwrap_err().message_bytes().unwrap().as_ref(),
                fields[2].as_bytes(),
                "{}",
                fields[0]
            );
        }
    }
    for (expression, expected) in [
        (r#""foobar" contains "oob""#, "1"),
        (r#""foobar" starts_with "foo""#, "1"),
        (r#""foobar" ends_with "foo""#, "0"),
        (r#""foobar" matches_glob "f?o*""#, "1"),
    ] {
        assert_eq!(
            vm.eval_expr(expression).unwrap().to_str().as_ref(),
            expected
        );
    }
    assert!(vm.eval_expr(r#""foobar" matches_regex "o+b""#).is_err());
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(name));
        for row in
            include_str!("../../../../tcl-syntax/tests/data/f5-matches-21.1.0.1-0.0.26.tsv").lines()
        {
            assert!(
                vm.eval_expr(tcl_test_support::fixture::tsv_fields(row).next().unwrap())
                    .is_err(),
                "{name}: {row}"
            );
        }
    }
}

#[allow(unused_imports)]
use crate::unit_prelude::*;

/// These boundaries are established below the VM by the shared expression
/// numeral scanner. The parse success and error shape are direct tclsh
/// 8.6.17 / 9.0.3 oracle rows; if a radix run or completed NaN payload
/// fuses with its suffix, `eval_expr` reaches a different AST or misses
/// C's bareword. The VM's comparison coercion is intentionally not the
/// lexeme-boundary assertion here.
#[test]
fn shared_expr_numeral_boundaries_reach_the_vm() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    assert!(vm.eval_expr("0b1ne 1").is_ok());
    assert!(vm.eval_expr("0xfne 1").is_ok());
    assert!(vm.eval_expr("0xffin {255}").is_ok());

    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    assert!(vm.eval_expr("0xfge 15").is_ok());
    assert!(vm.eval_expr("0d9lt 10").is_ok());
    for source in ["0 + 1_eq", "0 + 12x"] {
        assert!(
            vm.eval_expr(source)
                .unwrap_err()
                .message_unicode()
                .expect("Unicode fixture error")
                .to_string()
                .contains("invalid bareword"),
            "{source}"
        );
    }
    assert!(
        vm.eval_expr("NaN(1)x")
            .unwrap_err()
            .message_unicode()
            .expect("Unicode fixture error")
            .to_string()
            .starts_with("invalid bareword \"x\"")
    );
}
