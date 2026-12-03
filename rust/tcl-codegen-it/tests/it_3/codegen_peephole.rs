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

use tcl_codegen::codegen::{CodegenCtx, Instruction, Op, Operand};

use tcl_bytecode::SourceCommandBoundary;
use tcl_registry::CommandRegistry;

fn operation_site(end: &str) -> tcl_bytecode::NativeOperationSelectionSite {
    tcl_bytecode::NativeOperationSelectionSite {
        compiler_prerequisite: None,
        requirements: vec![tcl_runtime_api::CommandBindingIdentity::new(
            "return", "return",
        )],
        guard: tcl_runtime_api::CommandBindingGuard::BeforeArguments,
        end: end.to_owned(),
        source: tcl_lexer::SourceImage::document("return"),
        span: tcl_lexer::Span::new(0, 6),
        namespace: tcl_runtime_api::ByteNamespacePath::root(),
        namespace_context: None,
    }
}

#[test]
fn trailing_pop_keeps_the_operation_entry_boundary() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit("result");
    ctx.emit(Op::POP, vec![]);
    ctx.instructions[1]
        .native_operation_selections
        .push(operation_site("end"));
    ctx.emit(Op::DONE, vec![]);
    ctx.remove_trailing_pop();
    assert_eq!(ctx.instructions[1].op, Op::NOP);
    assert_eq!(
        ctx.instructions[1].native_operation_selections,
        [operation_site("end")]
    );
}

#[test]
fn tail_return_fold_keeps_selection_before_arguments() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.push_lit("");
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
    ctx.instructions[1]
        .native_operation_selections
        .push(operation_site("end"));
    ctx.fold_tail_return_to_done();
    let instruction = ctx.instructions.last().unwrap();
    assert_eq!(instruction.op, Op::DONE);
    assert_eq!(
        instruction.native_operation_selections,
        [operation_site("end")]
    );
}

#[test]
fn remove_trailing_pop_basic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit("hello");
    ctx.emit(Op::POP, vec![]);
    ctx.emit(Op::DONE, vec![]);
    assert_eq!(ctx.instructions.len(), 3);
    ctx.remove_trailing_pop();
    assert_eq!(ctx.instructions.len(), 2);
    assert_eq!(ctx.instructions[1].op, Op::DONE);
}

#[test]
fn remove_trailing_pop_preserves_catch() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit(Op::REVERSE, vec![Operand::Imm(2)]);
    ctx.emit(Op::POP, vec![]);
    ctx.emit(Op::DONE, vec![]);
    ctx.remove_trailing_pop();
    // Should NOT remove pop after reverse
    assert_eq!(ctx.instructions.len(), 3);
}

// The fold is keyed on the *plain-return* encoding, which C emits as
// `(code 0, level 1)` (`TclMergeReturnOptions` defaults `-level` to 1).
// `fold_tail_return_to_done_proc` and `fold_tail_return_toplevel_noop`
// must not use `(0, 0)`: under C semantics that is a fall-through, not a
// return, so it must never be
// what the `done` fold matches.
#[test]
fn fold_tail_return_to_done_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.push_lit("");
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
    ctx.fold_tail_return_to_done();
    assert_eq!(ctx.instructions.last().unwrap().op, Op::DONE);
}

/// `error msg` compiles to `returnImm 1 0` (`TclCompileErrorCmd`), which is
/// not a plain return and must survive the fold.
#[test]
fn fold_tail_return_non_zero_preserved() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.push_lit("");
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(1), Operand::Imm(0)]);
    ctx.fold_tail_return_to_done();
    assert_eq!(ctx.instructions.last().unwrap().op, Op::RETURN_IMM);
}

/// A `(0, 0)` pair is *not* a plain return — C only elides it because the
/// value push alone is equivalent — so the fold must leave it alone even in
/// a proc body, where a `done` would wrongly consume the options dict.
#[test]
fn fold_tail_return_level_zero_preserved() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.push_lit("");
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(0)]);
    ctx.fold_tail_return_to_done();
    assert_eq!(ctx.instructions.last().unwrap().op, Op::RETURN_IMM);
}

#[test]
fn fold_tail_return_toplevel_noop() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts()); // not proc
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
    ctx.fold_tail_return_to_done();
    // Top-level — not changed
    assert_eq!(ctx.instructions.last().unwrap().op, Op::RETURN_IMM);
}

#[test]
fn empty_terminal_marker_preserves_the_final_command_result() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.push_lit("result");
    ctx.emit(Op::POP, vec![]);
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("empty_end".into()), Operand::Imm(1)],
    );
    ctx.place_label("empty_end");
    ctx.emit(Op::DONE, vec![]);

    ctx.strip_empty_start_cmd();
    ctx.remove_trailing_pop();

    assert_eq!(ctx.instructions.len(), 2);
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    assert_eq!(ctx.instructions[1].op, Op::DONE);
    assert_eq!(ctx.into_function_asm(String::new()).labels["empty_end"], 1);
}

#[test]
fn empty_terminal_marker_preserves_catch_epilogue_and_operation_guards() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.emit(Op::REVERSE, vec![Operand::Imm(2)]);
    ctx.emit(Op::POP, vec![]);
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("empty_end".into()), Operand::Imm(1)],
    );
    ctx.place_label("empty_end");
    ctx.emit(Op::DONE, vec![]);
    ctx.strip_empty_start_cmd();
    ctx.remove_trailing_pop();
    assert_eq!(ctx.instructions[1].op, Op::POP);

    let done = ctx.instructions.pop().expect("done");
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("guard_end".into()), Operand::Imm(1)],
    );
    ctx.place_label("guard_end");
    ctx.instructions.push(done);
    ctx.instructions[2]
        .native_operation_selections
        .push(operation_site("guard_end"));
    ctx.strip_empty_start_cmd();
    assert_eq!(ctx.instructions[2].op, Op::START_CMD);
    assert_eq!(
        ctx.instructions[2].native_operation_selections,
        [operation_site("guard_end")]
    );
}

#[test]
fn strip_empty_start_cmd_removes_zero_width_replay_range() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.push_lit("already completed");
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("empty_end".into()), Operand::Imm(1)],
    );
    ctx.place_label("empty_end");
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("live_end".into()), Operand::Imm(1)],
    );
    ctx.push_lit("live command");
    ctx.place_label("live_end");

    ctx.strip_empty_start_cmd();

    assert_eq!(ctx.instructions.len(), 3);
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    assert_eq!(ctx.instructions[1].op, Op::START_CMD);
    let labels = ctx.into_function_asm(String::new()).labels;
    assert_eq!(labels["empty_end"], 1);
    assert_eq!(labels["live_end"], 3);
}

#[test]
fn strip_unused_start_cmd_no_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
    );
    ctx.push_lit_exact("42");
    ctx.emit(Op::DONE, vec![]);
    assert_eq!(ctx.instructions.len(), 3);
    ctx.strip_unused_start_cmd();
    // startCommand removed since no generic invoke
    assert_eq!(ctx.instructions.len(), 2);
    assert!(!ctx.instructions.iter().any(|i| i.op == Op::START_CMD));
}

#[test]
fn strip_unused_start_cmd_preserves_inline_replay_without_generic_invoke() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut replay = Instruction::new(
        Op::START_CMD,
        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
    );
    replay.source_cmd_text = tcl_lexer::SourceImage::document("list a b");
    replay.source_command_boundary = SourceCommandBoundary::InlineReplay;
    ctx.instructions.push(replay);
    ctx.push_lit("a b");
    ctx.emit(Op::DONE, vec![]);

    ctx.strip_unused_start_cmd();

    assert_eq!(ctx.instructions[0].op, Op::START_CMD);
    assert!(
        ctx.instructions[0]
            .source_command_boundary
            .is_inline_replay()
    );
}

#[test]
fn strip_unused_start_cmd_with_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
    );
    ctx.push_lit("cmd");
    ctx.emit(Op::INVOKE_STK1, vec![Operand::Imm(1)]);
    ctx.emit(Op::DONE, vec![]);
    let n = ctx.instructions.len();
    ctx.strip_unused_start_cmd();
    // Should keep startCommand since generic invoke exists
    assert_eq!(ctx.instructions.len(), n);
}

/// The `returnImm` proxy is keyed on the plain-return pair: a top-level
/// plain `return` is `(0, 1)` and must NOT read as a generic invoke, or
/// `startCommand` stops being stripped and the emitted bytes change.
#[test]
fn strip_unused_start_cmd_plain_return_is_not_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
    );
    ctx.push_lit("");
    ctx.push_lit("");
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
    ctx.strip_unused_start_cmd();
    assert!(!ctx.instructions.iter().any(|i| i.op == Op::START_CMD));
}

/// A non-plain `returnImm` (here `error msg`'s `(1, 0)`) still stands in for
/// a generic invoke, so `startCommand` is kept.
#[test]
fn strip_unused_start_cmd_non_plain_return_is_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
    );
    ctx.push_lit("boom");
    ctx.push_lit("");
    ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(1), Operand::Imm(0)]);
    ctx.strip_unused_start_cmd();
    assert!(ctx.instructions.iter().any(|i| i.op == Op::START_CMD));
}

#[test]
fn strip_unused_start_cmd_proc_always_keeps() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts()); // proc
    ctx.emit(
        Op::START_CMD,
        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
    );
    ctx.push_lit("42");
    ctx.emit(Op::DONE, vec![]);
    let n = ctx.instructions.len();
    ctx.strip_unused_start_cmd();
    // Proc always keeps startCommand
    assert_eq!(ctx.instructions.len(), n);
}

#[test]
fn fixup_top_level_removes_generic_tagged() {
    crate::install_surfaces();
    // A top-level generic invoke keeps no command boundary of its own:
    // tclsh 8.6 compiles `foo` as `push1 "foo"; invokeStk1 1; done`.
    let registry = CommandRegistry::build_default();
    let ir = tcl_compiler::lowering::lower_to_ir("foo", registry.facts());
    let cfg = tcl_compiler::cfg_builder::build_cfg_codegen(&ir, true);
    let top = tcl_codegen::codegen::codegen_module(&cfg, &ir, registry.facts())
        .expect("original source")
        .top_level;
    let ops: Vec<Op> = top.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::INVOKE_STK1), "{ops:?}");
    assert!(!ops.contains(&Op::START_CMD), "{ops:?}");
}

#[test]
fn fold_const_push_pop_nops_basic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit_verbatim("42");
    ctx.emit(Op::POP, vec![]);
    ctx.push_lit("result");
    ctx.emit(Op::DONE, vec![]);
    ctx.fold_const_push_pop_nops();
    // First push+pop → 3 nops
    assert_eq!(ctx.instructions[0].op, Op::NOP);
    assert_eq!(ctx.instructions[1].op, Op::NOP);
    assert_eq!(ctx.instructions[2].op, Op::NOP);
    // Rest unchanged
    assert_eq!(ctx.instructions[3].op, Op::PUSH1);
}

#[test]
fn discarded_substituting_push_retains_word_execution() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit("[incr ::count; set ::changed 1]");
    ctx.emit(Op::POP, vec![]);
    ctx.push_lit("${missing}");
    ctx.emit(Op::POP, vec![]);
    ctx.fold_const_push_pop_nops();
    assert_eq!(ctx.instructions.len(), 4);
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    assert_eq!(ctx.instructions[1].op, Op::POP);
    assert_eq!(ctx.instructions[2].op, Op::PUSH1);
    assert_eq!(ctx.instructions[3].op, Op::POP);
}

#[test]
fn strip_nodedup_tags_basic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit("x");
    let plain = ctx.instructions[0].comment.clone();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit_no_dedup("x");
    assert_ne!(ctx.instructions[0].comment, plain, "the push is marked");
    ctx.strip_nodedup_tags();
    assert_eq!(ctx.instructions[0].comment, plain, "the mark is gone");
}
