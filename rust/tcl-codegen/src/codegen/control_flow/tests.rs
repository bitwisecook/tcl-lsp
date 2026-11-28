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
#[test]
fn detect_div_by_zero() {
    let node = ExprNode::Binary {
        op: BinOp::Div,
        left: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        }),
        right: Box::new(ExprNode::Literal {
            text: "0".into(),
            start: 4,
            end: 5,
        }),
    };
    let result = detect_const_expr_error(&node);
    assert!(result.is_some());
    assert_eq!(result.unwrap().0, "divide by zero");
}

#[test]
fn no_error_for_non_zero() {
    let node = ExprNode::Binary {
        op: BinOp::Div,
        left: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        }),
        right: Box::new(ExprNode::Literal {
            text: "2".into(),
            start: 4,
            end: 5,
        }),
    };
    assert!(detect_const_expr_error(&node).is_none());
}
