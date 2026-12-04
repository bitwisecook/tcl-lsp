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
use crate::expr_ast::ExprNode;
use tcl_binding::command_binding::cfg::{Block, Function, Terminator};
use tcl_lexer::Span;

mod construction;
mod core_types;
mod defs;
mod dominators;

/// Intern `name` into `func` and insert a fresh block for it, returning
/// the [`BlockId`]. The shared test idiom for building a CFG by hand.
fn block(func: &mut Function, name: &str) -> BlockId {
    let id = func.intern_block(name);
    func.blocks.insert(id, Block::new(name));
    id
}

fn make_goto(target: BlockId) -> Terminator {
    Terminator::Goto { target, span: None }
}

fn make_branch(cond: &str, t: BlockId, f: BlockId) -> Terminator {
    Terminator::Branch {
        condition: ExprNode::Raw { text: cond.into() },
        true_target: t,
        false_target: f,
        span: None,
        condition_base: None,
    }
}

fn make_return() -> Terminator {
    Terminator::Return {
        tokens: None,
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        braced: false,
    }
}

/// `(func, [entry, then, else, end])` for a diamond CFG:
/// entry → branch → then/else → end → return.
fn diamond_cfg() -> Function {
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let then = block(&mut func, "then");
    let els = block(&mut func, "else");
    let end = block(&mut func, "end");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_branch("$x", then, els));
    func.blocks.get_mut(&then).unwrap().terminator = Some(make_goto(end));
    func.blocks.get_mut(&els).unwrap().terminator = Some(make_goto(end));
    func.blocks.get_mut(&end).unwrap().terminator = Some(make_return());
    func
}

/// Build a loop CFG: entry → header → branch → body → header / end
fn loop_cfg() -> Function {
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let header = block(&mut func, "header");
    let body = block(&mut func, "body");
    let end = block(&mut func, "end");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(header));
    func.blocks.get_mut(&header).unwrap().terminator = Some(make_branch("$i < 10", body, end));
    func.blocks.get_mut(&body).unwrap().terminator = Some(make_goto(header));
    func.blocks.get_mut(&end).unwrap().terminator = Some(make_return());
    func
}

/// Resolve a block name to its id in `func` (test convenience).
fn id_of(func: &Function, name: &str) -> BlockId {
    func.block_id(name).expect("block name interned")
}
