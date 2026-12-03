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
use tcl_compiler::expr_parser::parse_expr;
use tcl_compiler::static_loops::StaticEnv;
use tcl_compiler::static_loops::*;

fn selected_analysis_policy() -> FoldPolicy {
    let supplied = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = supplied.commands();
    let profile = registry.profile().unwrap();
    FoldPolicy::for_retained_entry(
        registry.facts(),
        Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        &tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    )
}
use tcl_compiler::command_binding::ir::Script;
use tcl_compiler::command_binding::ir::Statement;
use tcl_lexer::Span;
use tcl_values::expr::FoldPolicy;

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
fn analyse_forwards_for_statement_helper() {
    crate::install_surfaces();
    let for_stmt = Statement::For {
        span: sp(),
        init: script_of(vec![assign_const("i", "0")]),
        init_span: sp(),
        condition: parse_expr("$i < 2", None),
        condition_span: sp(),
        next: script_of(vec![incr("i", None)]),
        next_span: sp(),
        body: empty_script(),
        body_span: sp(),
        raw_args: Vec::new(),
        raw_tokens: None,
        condition_base: None,
    };
    let env = analyse_for_statement_with_dependencies(
        &for_stmt,
        &StaticEnv::new(),
        100,
        selected_analysis_policy(),
        None,
    )
    .expect("analysed")
    .values;
    assert_eq!(env.get("i"), Some(&StaticValue::int(2)));
}
