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

//! `incr`, `append`, `lappend` and `dict incr`: the value a cell update leaves, and the trust and plan it needs.

use super::*;

// evaluate_fixture_def for Incr.

fn incr_stmt(
    ssa: &mut SsaFunction,
    name: &str,
    amount: Option<&str>,
    old_ver: u32,
    new_ver: u32,
) -> SsaStatement {
    let sym = ssa.intern_var(name);
    let mut uses = HashMap::new();
    uses.insert(sym, old_ver);
    let mut defs = HashMap::new();
    defs.insert(sym, new_ver);
    SsaStatement {
        statement: Statement::Incr {
            span: Span::new(0, 0),
            name: name.into(),
            name_braced: false,
            amount: amount.map(String::from),
            amount_braced: false,
            safe_on_uninit: false,
        },
        uses,
        defs,
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    }
}

/// Without the whole-module trust fact there is no evidence a head still
/// denotes its registry command, so no resolved command answers — the
/// typed `incr` included; the same statement under the pristine stance
/// folds (#2164).
#[test]
fn evaluate_def_without_the_trust_fact_answers_for_no_command() {
    let mut ssa = bare_ssa();
    let stmt = incr_stmt(&mut ssa, "x", None, 1, 2);
    let x = ssa.var_symbol("x").unwrap();
    let mut values = HashMap::new();
    values.insert((x, 1), LatticeValue::Const(ConstValue::int(5)));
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
    assert_eq!(
        evaluate_pristine(&stmt, &values, &ssa, FoldPolicy::default()),
        LatticeValue::Const(ConstValue::int(6))
    );
}
