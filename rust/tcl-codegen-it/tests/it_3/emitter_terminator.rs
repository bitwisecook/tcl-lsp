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

use tcl_codegen::codegen::{CodegenCtx, Op, Operand};
use tcl_compiler::expr_ast::ExprNode;

use tcl_compiler::command_binding::cfg::{Function as CfgFunction, Terminator};
use tcl_registry::CommandRegistry;

fn lit(text: &str) -> ExprNode {
    ExprNode::Literal {
        text: text.into(),
        start: 0,
        end: u32::try_from(text.len()).unwrap(),
    }
}

/// A CFG whose interner maps `names` (in order) to ids, so terminator
/// targets can reference them. The first name is the entry.
fn cfg_with_blocks(names: &[&str]) -> CfgFunction {
    use tcl_compiler::command_binding::cfg::Block;
    let mut cfg = CfgFunction::new("::top", names[0]);
    for name in &names[1..] {
        let id = cfg.intern_block(*name);
        cfg.blocks.insert(id, Block::new(*name));
    }
    cfg
}

fn tgt(cfg: &CfgFunction, name: &str) -> tcl_compiler::command_binding::cfg::BlockId {
    cfg.block_id(name).expect("interned")
}

#[test]
fn emit_goto_with_fallthrough() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry", "next_0"]);
    let term = Terminator::Goto {
        target: tgt(&cfg, "next_0"),
        span: None,
    };
    ctx.emit_term(&cfg, &term, Some("next_0"));
    // No jump emitted on fallthrough
    assert_eq!(ctx.instructions, [] as [tcl_bytecode::Instruction; 0]);
}

#[test]
fn emit_goto_without_fallthrough() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry", "far_0"]);
    let term = Terminator::Goto {
        target: tgt(&cfg, "far_0"),
        span: None,
    };
    ctx.emit_term(&cfg, &term, Some("other_0"));
    assert_eq!(ctx.instructions.len(), 1);
    assert_eq!(ctx.instructions[0].op, Op::JUMP4);
}

#[test]
fn emit_branch_const_true() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry", "tt", "ft"]);
    let term = Terminator::Branch {
        condition: lit("1"),
        true_target: tgt(&cfg, "tt"),
        false_target: tgt(&cfg, "ft"),
        span: None,
        condition_base: None,
    };
    ctx.emit_term(&cfg, &term, Some("other"));
    assert_eq!(ctx.instructions[0].op, Op::JUMP4);
    // Jump target should be true branch
    assert!(matches!(
        &ctx.instructions[0].operands[0],
        Operand::Label(s) if s == "tt"
    ));
}

#[test]
fn emit_branch_const_false() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry", "tt", "ft"]);
    let term = Terminator::Branch {
        condition: lit("0"),
        true_target: tgt(&cfg, "tt"),
        false_target: tgt(&cfg, "ft"),
        span: None,
        condition_base: None,
    };
    ctx.emit_term(&cfg, &term, Some("other"));
    assert_eq!(ctx.instructions[0].op, Op::JUMP4);
    assert!(matches!(
        &ctx.instructions[0].operands[0],
        Operand::Label(s) if s == "ft"
    ));
}

#[test]
fn emit_branch_runtime() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry", "tt", "ft"]);
    let cond = ExprNode::Var {
        text: "$x".into(),
        name: "x".into(),
        start: 0,
        end: 2,
    };
    let term = Terminator::Branch {
        condition: cond,
        true_target: tgt(&cfg, "tt"),
        false_target: tgt(&cfg, "ft"),
        span: None,
        condition_base: None,
    };
    ctx.emit_term(&cfg, &term, Some("tt")); // true is fallthrough
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::JUMP_FALSE4));
}

#[test]
fn emit_return_proc_emits_done() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry"]);
    let term = Terminator::Return {
        expr_base: None,
        tokens: None,
        value: Some("hello".into()),
        value_word: None,
        span: None,
        expr: None,
        braced: false,
    };
    ctx.emit_term(&cfg, &term, None);
    assert_eq!(ctx.instructions.last().map(|i| i.op), Some(Op::DONE));
}

#[test]
fn emit_return_toplevel_emits_return_imm() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = cfg_with_blocks(&["entry"]);
    let term = Terminator::Return {
        expr_base: None,
        tokens: None,
        value: None,
        value_word: None,
        span: None,
        expr: None,
        braced: false,
    };
    ctx.emit_term(&cfg, &term, None);
    let last = ctx.instructions.last().expect("terminator emitted");
    assert_eq!(last.op, Op::RETURN_IMM);
    // A plain `return` outside a proc is C's `returnImm 0 1`
    // (`TclMergeReturnOptions` defaults `-level` to 1). `(0, 0)` would fall
    // through to the next instruction instead of ending the script.
    assert_eq!(last.operands, vec![Operand::Imm(0), Operand::Imm(1)]);
}

#[test]
fn jump_table_not_for_plain_branch() {
    use tcl_compiler::command_binding::cfg::Block;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let cfg = CfgFunction::new("::top", "entry_0");
    let blk = Block::new("entry_0");
    let mut skip = std::collections::HashSet::new();
    assert!(!ctx.try_emit_jump_table(&cfg, &blk, None, &mut skip));
}

#[test]
fn jump_table_emitted_for_str_eq_chain() {
    use tcl_compiler::command_binding::cfg::{Block, BlockId, Function as CfgFunction};
    use tcl_compiler::expr_ast::{BinOp, ExprNode};
    fn str_eq_branch(
        subj_name: &str,
        pattern: &str,
        true_tgt: BlockId,
        false_tgt: BlockId,
    ) -> Terminator {
        Terminator::Branch {
            condition: ExprNode::Binary {
                op: BinOp::StrEq,
                left: Box::new(ExprNode::Var {
                    text: format!("${subj_name}"),
                    name: subj_name.into(),
                    start: 0,
                    end: 0,
                }),
                right: Box::new(ExprNode::Literal {
                    text: pattern.into(),
                    start: 0,
                    end: u32::try_from(pattern.len()).unwrap(),
                }),
            },
            true_target: true_tgt,
            false_target: false_tgt,
            span: None,
            condition_base: None,
        }
    }
    crate::install_surfaces();

    // Chain: d1 ("a" → arm_a) → d2 ("b" → arm_b) → d3 (goto default).
    // d3 is an intermediate dispatch block with a bare Goto.
    let mut cfg = CfgFunction::new("::top", "entry");
    for name in ["d1", "d2", "d3", "arm_a", "arm_b", "default"] {
        let id = cfg.intern_block(name);
        cfg.blocks.insert(id, Block::new(name));
    }
    let id = |c: &CfgFunction, n: &str| c.block_id(n).unwrap();
    let (d1, d2, d3) = (id(&cfg, "d1"), id(&cfg, "d2"), id(&cfg, "d3"));
    let (arm_a, arm_b, default) = (id(&cfg, "arm_a"), id(&cfg, "arm_b"), id(&cfg, "default"));

    cfg.blocks.get_mut(&d1).unwrap().terminator = Some(str_eq_branch("x", "a", arm_a, d2));
    cfg.blocks.get_mut(&d2).unwrap().terminator = Some(str_eq_branch("x", "b", arm_b, d3));
    cfg.blocks.get_mut(&d3).unwrap().terminator = Some(Terminator::Goto {
        target: default,
        span: None,
    });

    let registry = CommandRegistry::build_default();

    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut skip = std::collections::HashSet::new();
    let d1_blk = cfg.blocks[&d1].clone();
    let emitted = ctx.try_emit_jump_table(&cfg, &d1_blk, Some("default"), &mut skip);
    assert!(emitted, "expected jump table emission");
    assert!(skip.contains("d2"), "expected d2 to be skipped");
    assert!(skip.contains("d3"), "expected d3 to be skipped");

    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::JUMP_TABLE));
}
#[test]
fn scalar_command_conditions_use_result_geometry_without_command_name_classification() {
    crate::install_surfaces();
    // A condition that is one command substitution is converted to a
    // number before the branch through 8.5 and not after, whatever the
    // command is named.
    for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [
            "[catch {set x 1}]",
            "[::catch {set x 1}]",
            "[\"catch\" {set x 1}]",
            "[original_catch {set x 1}]",
            "[set x 0]",
            "[catch {set x 1}; set x 0]",
        ] {
            let body = crate::compiled::proc_body(
                release,
                "",
                &format!("if {{{source}}} {{set y 1}} else {{set y 2}}"),
            );
            let branch = body
                .instructions
                .iter()
                .position(|instruction| {
                    matches!(
                        instruction.op,
                        Op::JUMP_TRUE1 | Op::JUMP_TRUE4 | Op::JUMP_FALSE1 | Op::JUMP_FALSE4
                    )
                })
                .unwrap_or_else(|| panic!("{release}/{source}: no branch"));
            let converted = body.instructions[branch - 1].op == Op::TRY_CVT_TO_NUMERIC;
            assert_eq!(
                converted,
                matches!(release, "tcl8.4" | "tcl8.5"),
                "{release}/{source}: {:?}",
                crate::compiled::ops(&body)
            );
        }
    }
}
