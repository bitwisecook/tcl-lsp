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

//! T100 for coerced operands: branch conditions, `switch` subjects, expression operands and nested command substitutions.

use super::*;

/// `extract_guard_var` and `collect_coercion_operands` each recurse once
/// per `ExprNode` level, so both need a depth cap. 3000-deep trees are
/// past the crash range and past `MAX_EXPR_NODE_DEPTH` (256); the
/// assertion is that each returns at all.
#[test]
fn deeply_nested_expr_guard_and_coercion_walks_survive() {
    // A 3000-deep nested-unary tree drives both walkers' recursion.
    let mut node = ExprNode::Var {
        text: "$x".into(),
        name: "x".into(),
        start: 0,
        end: 2,
    };
    for _ in 0..3000 {
        node = ExprNode::Unary {
            op: crate::expr_ast::UnaryOp::Not,
            operand: Box::new(node),
        };
    }
    let _ = extract_guard_var(&node, false, 0, tcl_lexer::LexerConfig::default());
    let mut out = Vec::new();
    collect_coercion_operands(
        &node,
        true,
        &mut out,
        0,
        (
            tcl_lexer::LexerConfig::default(),
            tcl_dialect::LexerGrammar::default(),
        ),
    );
}
