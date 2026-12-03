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
use crate::command_binding::ir::{ForeachIterator, IfClause, Script};
use tcl_lexer::Span;

#[test]
fn defs_from_empty_script() {
    let script = Script::new();
    assert_eq!(defs_from_ir_script(&script), [] as [std::string::String; 0]);
}

/// `expr_has_command` and
/// `collect_expr_commands` each recurse once per `ExprNode` level, so both
/// need a depth cap. A tree built directly is unbounded (the
/// Pratt parser caps its own output at 256) and empirically overflowed
/// the native stack (SIGABRT) in the low thousands of levels on a 2 MiB
/// thread. 3000 is past that crash range and past `MAX_EXPR_NODE_DEPTH`
/// (256); the assertion is that each returns at all.
#[test]
fn deeply_nested_expr_command_walks_survive() {
    use crate::expr_ast::UnaryOp;
    let mut node = ExprNode::Command {
        text: "[x]".into(),
        start: 0,
        end: 3,
    };
    for _ in 0..3000 {
        node = ExprNode::Unary {
            op: UnaryOp::Not,
            operand: Box::new(node),
        };
    }
    let _ = expr_has_command(&node);
    let mut cmds = Vec::new();
    collect_expr_commands(&node, &mut cmds);
}

#[test]
fn defs_from_assign() {
    let script = Script::from_statements(vec![Statement::AssignConst {
        span: Span::new(0, 7),
        name: "x".into(),
        name_braced: false,
        value: "1".into(),
        value_span: None,
    }]);
    assert_eq!(defs_from_ir_script(&script), vec!["x"]);
}

#[test]
fn defs_from_call_defs() {
    let script = Script::from_statements(vec![Statement::Call {
        span: Span::new(0, 10),
        command: "set".into(),
        canonical_command: None,
        args: vec!["x".into(), "1".into()],
        defs: vec!["x".into()],
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    }]);
    assert_eq!(defs_from_ir_script(&script), vec!["x"]);
}

#[test]
fn defs_from_nested_if() {
    let script = Script::from_statements(vec![Statement::If {
        span: Span::new(0, 30),
        clauses: vec![IfClause {
            condition: ExprNode::Literal {
                text: "1".into(),
                start: 0,
                end: 1,
            },
            condition_span: Span::new(3, 4),
            body: Script::from_statements(vec![Statement::AssignConst {
                span: Span::new(6, 13),
                name: "y".into(),
                name_braced: false,
                value: "2".into(),
                value_span: None,
            }]),
            body_span: Span::new(5, 14),
            condition_base: None,
        }],
        else_body: None,
        else_span: None,
    }]);
    assert_eq!(defs_from_ir_script(&script), vec!["y"]);
}

/// `collect_defs_from_script`
/// recurses once per nested `If`/`For`/`While`/`Foreach`/`Catch`/`Try`/
/// `Switch` body, so it needs a depth cap of its own.
/// Transitively bounded to `MAX_LOWER_NEST_DEPTH` (256) by the lowering
/// pass today, so this is defence-in-depth / consistency with every
/// other full-tree walker in this crate, not a currently-reproducible
/// crash. 2000 levels is comfortably past this new cap; the assertion
/// is that `defs_from_ir_script` returns at all, not what it returns.
#[test]
fn deeply_nested_if_survives_defs_from_ir_script() {
    const DEPTH: usize = 2000;
    let leaf = Statement::AssignConst {
        span: Span::new(0, 0),
        name: "leaf".into(),
        name_braced: false,
        value: "1".into(),
        value_span: None,
    };
    let mut script = Script::from_statements(vec![leaf]);
    for _ in 0..DEPTH {
        script = Script::from_statements(vec![Statement::If {
            span: Span::new(0, 0),
            clauses: vec![IfClause {
                condition: ExprNode::Literal {
                    text: "1".into(),
                    start: 0,
                    end: 1,
                },
                condition_span: Span::new(0, 0),
                body: script,
                body_span: Span::new(0, 0),
                condition_base: None,
            }],
            else_body: None,
            else_span: None,
        }]);
    }

    // 2000 levels of nesting exceeds the new 256-deep cap, so the
    // innermost `leaf` def is never reached — the assertion is that
    // this returns at all (no stack overflow), not what it returns.
    let _ = defs_from_ir_script(&script);
}

#[test]
fn defs_from_foreach() {
    let script = Script::from_statements(vec![Statement::Foreach {
        span: Span::new(0, 30),
        iterators: vec![ForeachIterator {
            vars: vec!["k".into(), "v".into()],
            list_arg: "$d".into(),
            list_braced: false,
        }],
        body: Script::new(),
        body_span: Span::new(20, 25),
        is_lmap: false,
        raw_args: vec![],
        is_dict_iteration: false,
        is_array_iteration: false,
        raw_tokens: None,
    }]);
    assert_eq!(defs_from_ir_script(&script), vec!["k", "v"]);
}

#[test]
fn ir_destination_inventory_keeps_literal_data_and_refuses_computed_names() {
    let assign = |name: &str, braced| Statement::AssignConst {
        span: Span::new(0, 0),
        name: name.into(),
        name_braced: braced,
        value: "VALUE".into(),
        value_span: None,
    };
    let script = Script::from_statements(vec![
        assign("$literal", true),
        assign("${literal}", true),
        assign("", true),
        assign("arr($index)", true),
        assign("$computed", false),
        Statement::Foreach {
            span: Span::new(0, 0),
            iterators: vec![ForeachIterator {
                vars: vec![
                    "$iterator".into(),
                    "${iterator}".into(),
                    String::new(),
                    "array(key)".into(),
                ],
                list_arg: "ONE TWO THREE FOUR".into(),
                list_braced: true,
            }],
            body: Script::from_statements(vec![assign("nested", false)]),
            body_span: Span::new(0, 0),
            is_lmap: false,
            raw_args: Vec::new(),
            is_dict_iteration: false,
            is_array_iteration: false,
            raw_tokens: None,
        },
    ]);
    assert_eq!(
        defs_from_ir_script(&script),
        [
            "$literal",
            "${literal}",
            "",
            "arr($index)",
            "$iterator",
            "${iterator}",
            "",
            "array(key)",
            "nested"
        ]
    );
    assert!(structural_variable_write_projection(&script.statements[4]).opaque_variable_frame);
}

#[test]
fn defs_from_catch() {
    let script = Script::from_statements(vec![Statement::Catch {
        span: Span::new(0, 30),
        body: Script::from_statements(vec![Statement::AssignConst {
            span: Span::new(7, 14),
            name: "inner".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        }]),
        body_span: Span::new(6, 15),
        result_var: Some("result".into()),
        options_var: None,
        raw_args: vec![],
        tokens: None,
    }]);
    let d = defs_from_ir_script(&script);
    assert!(d.contains(&"inner".to_string()));
    assert!(d.contains(&"result".to_string()));
}

#[test]
fn collect_expr_command_nodes() {
    let expr = ExprNode::Command {
        text: "[set x 1]".into(),
        start: 0,
        end: 9,
    };
    let mut cmds = Vec::new();
    collect_expr_commands(&expr, &mut cmds);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0], "[set x 1]");
}
