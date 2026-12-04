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
fn constant_boolean_guards_follow_the_selected_number_syntax() {
    use crate::expr_ast::ExprNode;
    use tcl_dialect::NumberSyntax;

    let evaluate = |text: &str, numbers| {
        super::const_bool(
            &ExprNode::Literal {
                text: text.into(),
                start: 0,
                end: u32::try_from(text.len()).unwrap(),
            },
            numbers,
        )
    };
    assert_eq!(evaluate("08", NumberSyntax::Tcl85), None);
    assert_eq!(evaluate("08", NumberSyntax::Tcl90), Some(true));
    assert_eq!(evaluate("NaN", NumberSyntax::Tcl90), None);
    assert_eq!(evaluate("TRUE", NumberSyntax::Jim), None);
    assert_eq!(evaluate("true", NumberSyntax::Jim), Some(true));
}

/// `walk_eager` recurses once per
/// `ExprNode` level, so it needs a depth cap. A tree built
/// directly is unbounded (the Pratt parser caps its own output at 256)
/// and empirically overflowed the native stack (SIGABRT) in the low
/// thousands of levels on a 2 MiB thread. 3000 is past that crash range
/// and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that it returns
/// at all.
#[test]
fn deeply_nested_walk_eager_survives() {
    use crate::expr_ast::{ExprNode, UnaryOp};
    let mut node = ExprNode::Literal {
        text: "1".into(),
        start: 0,
        end: 1,
    };
    for _ in 0..3000 {
        node = ExprNode::Unary {
            op: UnaryOp::Neg,
            operand: Box::new(node),
        };
    }
    let mut count = 0usize;
    super::walk_eager(&node, tcl_dialect::NumberSyntax::default(), &mut |_| {
        count += 1;
    });
    // The visitor ran without overflowing the native stack; it stops
    // descending at the cap, so it visits at most ~257 nodes here.
    assert!(count >= 1);
}
