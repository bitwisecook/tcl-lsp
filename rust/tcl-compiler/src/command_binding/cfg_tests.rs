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

//! Tests of the control-flow graph types as binding fills them.

use super::cfg::*;
use super::ir::*;
use crate::expr_ast::ExprNode;
use std::collections::{HashMap, HashSet};
use tcl_lexer::Span;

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

fn make_branch(cond_text: &str, t: BlockId, f: BlockId) -> Terminator {
    Terminator::Branch {
        condition: ExprNode::Raw {
            text: cond_text.into(),
        },
        true_target: t,
        false_target: f,
        span: None,
        condition_base: None,
    }
}

fn make_return(value: Option<&str>) -> Terminator {
    Terminator::Return {
        expr_base: None,
        tokens: None,
        value: value.map(String::from),
        value_word: None,
        span: None,
        expr: None,
        braced: false,
    }
}

// Terminator tests

#[test]
fn goto_successors() {
    let t = make_goto(BlockId(2));
    assert_eq!(t.successors(), vec![BlockId(2)]);
}

#[test]
fn branch_successors() {
    let t = make_branch("$x", BlockId(1), BlockId(2));
    let mut succs = t.successors();
    succs.sort_unstable();
    assert_eq!(succs, vec![BlockId(1), BlockId(2)]);
}

#[test]
fn return_successors() {
    let t = make_return(Some("1"));
    assert_eq!(
        t.successors(),
        [] as [crate::command_binding::cfg::BlockId; 0]
    );
}

#[test]
fn terminator_span_none() {
    let t = make_goto(BlockId(0));
    assert!(t.span().is_none());
}

#[test]
fn terminator_span_some() {
    let t = Terminator::Goto {
        target: BlockId(0),
        span: Some(Span::new(0, 5)),
    };
    assert_eq!(t.span(), Some(Span::new(0, 5)));
}

// Interner tests

#[test]
fn intern_assigns_creation_order_ids() {
    let mut func = Function::new("::test", "entry");
    assert_eq!(func.entry, BlockId(0));
    assert_eq!(func.block_name(BlockId(0)), "entry");
    let a = func.intern_block("a");
    let b = func.intern_block("b");
    assert_eq!(a, BlockId(1));
    assert_eq!(b, BlockId(2));
    // Re-interning a known name returns the existing id.
    assert_eq!(func.intern_block("a"), a);
    assert_eq!(func.block_id("b"), Some(b));
    assert_eq!(func.block_id("missing"), None);
}

// AOT-clean classifier tests

/// A dynamic barrier (`eval $x`) — the marker that blocks full AOT.
fn barrier_stmt() -> Statement {
    Statement::Barrier {
        span: Span::new(0, 0),
        reason: "eval with dynamic body".into(),
        command: "eval".into(),
        canonical_command: None,
        args: vec!["$x".into()],
        tokens: None,
    }
}

#[test]
fn aot_clean_when_no_barrier() {
    // A barrier-free function (here: just an empty entry block) is AOT-clean.
    let f = Function::new("::p", "entry");
    assert!(f.is_aot_clean());
}

#[test]
fn not_aot_clean_with_barrier() {
    let mut f = Function::new("::p", "entry");
    let entry = f.entry;
    f.blocks
        .get_mut(&entry)
        .unwrap()
        .statements
        .push(barrier_stmt());
    assert!(!f.is_aot_clean());
}

#[test]
fn the_unseen_call_marker_does_not_block_aot() {
    let mut f = Function::new("::p", "entry");
    let entry = f.entry;
    f.blocks
        .get_mut(&entry)
        .unwrap()
        .statements
        .push(Statement::unseen_call_marker(Span::new(0, 0)));
    assert!(f.is_aot_clean());
}

#[test]
fn module_aot_coverage_counts_clean_functions() {
    // top-level clean, `::p` has a barrier, `::q` clean → 2 of 3.
    let mut p = Function::new("::p", "entry");
    let p_entry = p.entry;
    p.blocks
        .get_mut(&p_entry)
        .unwrap()
        .statements
        .push(barrier_stmt());
    let issuer = crate::command_binding::ir::Module::default().procedure_ids;
    let mut procedures = HashMap::new();
    procedures.insert(issuer.allocate(), p);
    procedures.insert(issuer.allocate(), Function::new("::q", "entry"));
    let m = CfgModule {
        top_level: Function::new("::top", "entry"),
        procedures,
        declared_frame_procedures: HashMap::new(),
    };
    assert_eq!(m.aot_clean_count(), (2, 3));
}

// Block tests

#[test]
fn empty_block() {
    let block = Block::new("entry");
    assert_eq!(block.name, "entry");
    assert_eq!(
        block.statements,
        [] as [crate::command_binding::ir::Statement; 0]
    );
    assert!(block.terminator.is_none());
    assert_eq!(
        block.successors(),
        [] as [crate::command_binding::cfg::BlockId; 0]
    );
}

#[test]
fn block_with_goto() {
    let mut block = Block::new("b1");
    block.terminator = Some(make_goto(BlockId(2)));
    assert_eq!(block.successors(), vec![BlockId(2)]);
}

#[test]
fn block_with_statements() {
    let mut block = Block::new("b1");
    block.statements.push(Statement::AssignConst {
        span: Span::new(0, 10),
        name: "x".into(),
        name_braced: false,
        value: "1".into(),
        value_span: None,
    });
    block.terminator = Some(make_return(None));
    assert_eq!(block.statements.len(), 1);
    assert_eq!(
        block.successors(),
        [] as [crate::command_binding::cfg::BlockId; 0]
    );
}

// Function tests

#[test]
fn new_function_has_entry() {
    let func = Function::new("::test", "entry_1");
    assert_eq!(func.name, "::test");
    assert_eq!(func.block_name(func.entry), "entry_1");
    assert!(func.blocks.contains_key(&func.entry));
}

#[test]
fn predecessors_simple() {
    // entry → b1 → b2
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let b1 = block(&mut func, "b1");
    let b2 = block(&mut func, "b2");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(b1));
    func.blocks.get_mut(&b1).unwrap().terminator = Some(make_goto(b2));
    func.blocks.get_mut(&b2).unwrap().terminator = Some(make_return(None));

    let preds = func.predecessors();
    assert_eq!(preds[&entry].len(), 0);
    assert_eq!(preds[&b1], HashSet::from([entry]));
    assert_eq!(preds[&b2], HashSet::from([b1]));
}

#[test]
fn predecessors_branch() {
    // entry → (branch) → then / else → end
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let then = block(&mut func, "then");
    let els = block(&mut func, "else");
    let end = block(&mut func, "end");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_branch("$x", then, els));
    func.blocks.get_mut(&then).unwrap().terminator = Some(make_goto(end));
    func.blocks.get_mut(&els).unwrap().terminator = Some(make_goto(end));
    func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

    let preds = func.predecessors();
    assert_eq!(preds[&entry].len(), 0);
    assert_eq!(preds[&then], HashSet::from([entry]));
    assert_eq!(preds[&els], HashSet::from([entry]));
    assert_eq!(preds[&end], HashSet::from([then, els]));
}

#[test]
fn reachable_blocks_simple() {
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let b1 = block(&mut func, "b1");
    let unreachable = block(&mut func, "unreachable");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(b1));
    func.blocks.get_mut(&b1).unwrap().terminator = Some(make_return(None));

    let reachable = func.reachable_blocks();
    assert!(reachable.contains(&entry));
    assert!(reachable.contains(&b1));
    assert!(!reachable.contains(&unreachable));
}

#[test]
fn reachable_blocks_with_loop() {
    // entry → header → (branch) → body → header / end
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let header = block(&mut func, "header");
    let body = block(&mut func, "body");
    let end = block(&mut func, "end");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(header));
    func.blocks.get_mut(&header).unwrap().terminator = Some(make_branch("$i < 10", body, end));
    func.blocks.get_mut(&body).unwrap().terminator = Some(make_goto(header));
    func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

    let reachable = func.reachable_blocks();
    assert_eq!(reachable.len(), 4);
    assert!(reachable.contains(&entry));
    assert!(reachable.contains(&header));
    assert!(reachable.contains(&body));
    assert!(reachable.contains(&end));
}

#[test]
fn reverse_postorder_diamond() {
    // entry → (branch) → then / else → end
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let then = block(&mut func, "then");
    let els = block(&mut func, "else");
    let end = block(&mut func, "end");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_branch("$x", then, els));
    func.blocks.get_mut(&then).unwrap().terminator = Some(make_goto(end));
    func.blocks.get_mut(&els).unwrap().terminator = Some(make_goto(end));
    func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

    let rpo = func.reverse_postorder();
    // entry comes first, end comes last
    assert_eq!(rpo[0], entry);
    assert_eq!(*rpo.last().unwrap(), end);
    // then and else are between entry and end
    let then_pos = rpo.iter().position(|n| *n == then).unwrap();
    let else_pos = rpo.iter().position(|n| *n == els).unwrap();
    let end_pos = rpo.iter().position(|n| *n == end).unwrap();
    assert!(then_pos < end_pos);
    assert!(else_pos < end_pos);
}

#[test]
fn reverse_postorder_loop() {
    // entry → header → (branch) → body → header / end
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    let header = block(&mut func, "header");
    let body = block(&mut func, "body");
    let end = block(&mut func, "end");
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(header));
    func.blocks.get_mut(&header).unwrap().terminator = Some(make_branch("$i < 10", body, end));
    func.blocks.get_mut(&body).unwrap().terminator = Some(make_goto(header));
    func.blocks.get_mut(&end).unwrap().terminator = Some(make_return(None));

    let rpo = func.reverse_postorder();
    assert_eq!(rpo[0], entry);
    // header before body (non-back-edge predecessor)
    let header_pos = rpo.iter().position(|n| *n == header).unwrap();
    let body_pos = rpo.iter().position(|n| *n == body).unwrap();
    assert!(header_pos < body_pos);
}

// Module tests

// Clone and equality

#[test]
fn clone_preserves_equality() {
    let mut func = Function::new("::test", "entry");
    let entry = func.entry;
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return(Some("0")));
    let cloned = func.clone();
    assert_eq!(func, cloned);
}

// LoopNode

#[test]
fn loop_node_metadata() {
    let mut func = Function::new("::test", "entry");
    let for_header = func.intern_block("for_header_1");
    let for_end = func.intern_block("for_end_1");
    func.loop_nodes.insert(
        for_end,
        LoopNode {
            executed_source: None,
            entry_block: for_header,
            start: for_header,
            span: Span::new(0, 30),
            statement: Statement::For {
                span: Span::new(0, 30),
                init: crate::command_binding::ir::Script::new(),
                init_span: Span::new(0, 0),
                condition: crate::expr_ast::ExprNode::Literal {
                    text: "1".into(),
                    start: 0,
                    end: 0,
                },
                condition_span: Span::new(0, 0),
                next: crate::command_binding::ir::Script::new(),
                next_span: Span::new(0, 0),
                body: crate::command_binding::ir::Script::new(),
                body_span: Span::new(0, 0),
                raw_args: Vec::new(),
                raw_tokens: None,
                condition_base: None,
            },
        },
    );
    assert!(func.loop_nodes.contains_key(&for_end));
    assert_eq!(func.loop_nodes[&for_end].entry_block, for_header);
}
