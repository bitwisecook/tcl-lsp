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

//! Peephole optimisation passes.
//!
//! Post-emission passes that clean up the instruction stream to match
//! tclsh 9.0 output.

use super::statements::{CATCH_RESULT_TAG, NO_DEDUP_TAG, SC_GENERIC_TAG};
use super::{CodegenCtx, Instruction, Op, Operand};

/// The instructions C's `IsCompactibleCompileEnv` refuses to compact around:
/// a command invoke, a run-time `eval`/`expr`, a yield or an upvar-family
/// link, any of which can change the command table or the frame while the
/// bytecode runs.
const COMPACTION_HAZARDS: [Op; 11] = [
    Op::INVOKE_STK1,
    Op::INVOKE_STK4,
    Op::INVOKE_EXPANDED,
    Op::INVOKE_REPLACE,
    Op::EVAL_STK,
    Op::EXPR_STK,
    Op::YIELD,
    Op::YIELD_TO_INVOKE,
    Op::UPVAR,
    Op::NSUPVAR,
    Op::VARIABLE,
];

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
impl CodegenCtx<'_> {
    /// Remove `pop` immediately before the final `done`.
    ///
    /// In tclsh, the last command's result stays on TOS and `done`
    /// returns it.  Our codegen always pops after each statement, so
    /// the final `pop; done` pair should be collapsed to `done`.
    pub fn remove_trailing_pop(&mut self) {
        if self.instructions.len() < 2 {
            return;
        }
        let n = self.instructions.len();
        if self.instructions[n - 1].op != Op::DONE {
            return;
        }
        if self.instructions[n - 2].op != Op::POP {
            return;
        }
        // Nor does the pop of `catch`'s stored result, or the one behind the
        // `reverse` of a compiled `try`, end a statement.
        if self.instructions[n - 2].comment == CATCH_RESULT_TAG {
            return;
        }
        if n >= 3 && self.instructions[n - 3].op == Op::REVERSE {
            return;
        }

        let done_old_idx = n - 1;
        let pop_idx = n - 2;
        self.instructions.remove(pop_idx);

        // Labels that pointed at the old done index now point at the
        // new position (shifted down by one).
        let done_new_idx = self.instructions.len() - 1;
        for pos in self.label_positions.values_mut() {
            if *pos == done_old_idx {
                *pos = done_new_idx;
            }
        }
    }

    /// Drop a trailing `pop` so the value it discarded stays on the stack.
    /// Labels placed after it (at the end of the stream) move back with it.
    pub fn take_back_trailing_pop(&mut self) {
        if self.instructions.last().is_none_or(|i| i.op != Op::POP) {
            return;
        }
        let old_end = self.instructions.len();
        self.instructions.pop();
        let new_end = self.instructions.len();
        for pos in self.label_positions.values_mut() {
            if *pos == old_end {
                *pos = new_end;
            }
        }
    }

    /// Blank a `not` that a conditional jump follows and turn the jump round, as
    /// `ConvertZeroEffectToNOP` does, unless something leads to the jump. The
    /// `not` of a literal is not blanked: C runs a constant part on its own.
    pub fn fold_negated_jumps(&mut self) {
        if !self.vm_release().optimises_bytecode() {
            return;
        }
        let targets = self.jump_targets();
        for at in 1..self.instructions.len() {
            let constant = at > 1 && matches!(self.instructions[at - 2].op, Op::PUSH1 | Op::PUSH4);
            if self.instructions[at - 1].op != Op::NOT || constant || targets.contains(&at) {
                continue;
            }
            let turned = match self.instructions[at].op {
                Op::JUMP_TRUE1 => Op::JUMP_FALSE1,
                Op::JUMP_FALSE1 => Op::JUMP_TRUE1,
                Op::JUMP_TRUE4 => Op::JUMP_FALSE4,
                Op::JUMP_FALSE4 => Op::JUMP_TRUE4,
                _ => continue,
            };
            self.instructions[at].op = turned;
            self.instructions[at - 1].op = Op::NOP;
        }
    }

    /// Replace `push; pop` with a `nop` per byte they took (3, or 6 under Tcl
    /// 9.1's 5-byte `push`), as `ConvertZeroEffectToNOP` of `tclOptimize.c`
    /// does, unless a jump or a `startCommand` leads to the `pop`.
    pub fn fold_const_push_pop_nops(&mut self) {
        if !self.vm_release().optimises_bytecode() {
            return;
        }
        let targets = self.jump_targets();
        let encoding = self.operand_encoding();
        let mut folded = Vec::with_capacity(self.instructions.len());
        let mut moved = Vec::with_capacity(self.instructions.len() + 1);
        let mut instructions = std::mem::take(&mut self.instructions)
            .into_iter()
            .enumerate()
            .peekable();
        while let Some((_, instruction)) = instructions.next() {
            moved.push(folded.len());
            let size = instruction.op.encoded_size(encoding);
            if matches!(instruction.op, Op::PUSH1 | Op::PUSH4)
                && let Some((_, pop)) =
                    instructions.next_if(|(at, next)| next.op == Op::POP && !targets.contains(at))
            {
                moved.push(folded.len() + 1);
                let blanked = size + pop.op.encoded_size(encoding);
                folded.extend((0..blanked).map(|_| Instruction::new(Op::NOP, vec![])));
            } else {
                folded.push(instruction);
            }
        }
        moved.push(folded.len());
        // An inline form given up on leaves its labels past the end.
        for position in self.label_positions.values_mut() {
            *position = moved.get(*position).copied().unwrap_or(folded.len());
        }
        self.instructions = folded;
    }

    /// Re-dedup push operands whose earliest slot was nop-ed.
    ///
    /// After `fold_const_push_pop_nops` converts dead `push; pop`
    /// pairs to nops, surviving push instructions may reference later
    /// literal slots that duplicate an earlier nop-ed slot.  Patch
    /// surviving pushes to reuse the earliest occurrence only if that
    /// slot is no longer referenced by any other surviving push.
    pub fn dedup_push_literals(&mut self) {
        let entries = self.literals.entries().to_vec();

        // Collect literal indices still referenced by surviving pushes.
        let mut live_indices: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for instr in &self.instructions {
            if matches!(instr.op, Op::PUSH1 | Op::PUSH4)
                && let Some(&Operand::Imm(idx)) = instr.operands.first()
            {
                let idx = idx as usize;
                if idx < entries.len() {
                    live_indices.insert(idx);
                }
            }
        }

        // Build first-occurrence map.
        let mut first: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for (idx, val) in entries.iter().enumerate() {
            first.entry(val.as_str()).or_insert(idx);
        }

        // Patch surviving pushes to use the earliest slot, but only
        // when that earliest slot is NOT live.
        for i in 0..self.instructions.len() {
            if !matches!(self.instructions[i].op, Op::PUSH1 | Op::PUSH4) {
                continue;
            }
            // Skip no-dedup pushes
            if self.instructions[i].comment.contains(NO_DEDUP_TAG) {
                continue;
            }
            if let Some(&Operand::Imm(lit_idx)) = self.instructions[i].operands.first() {
                let lit_idx = lit_idx as usize;
                if lit_idx < entries.len() {
                    let earliest = first[entries[lit_idx].as_str()];
                    if earliest != lit_idx && !live_indices.contains(&earliest) {
                        let mut new_operands = self.instructions[i].operands.clone();
                        new_operands[0] = Operand::Imm(earliest as i32);
                        let mut new_instr = Instruction::new(self.instructions[i].op, new_operands);
                        new_instr.comment.clone_from(&self.instructions[i].comment);
                        self.instructions[i] = new_instr;
                        live_indices.remove(&lit_idx);
                        live_indices.insert(earliest);
                    }
                }
            }
        }
    }

    /// Replace a final plain `returnImm 0 1` with `done`.
    ///
    /// tclsh uses `done` for the proc body's last return, not `returnImm`
    /// (`TclCompileReturnCmd`'s `INST_DONE` optimisation — in fact C folds *any*
    /// plain `return` in a proc with no enclosing `catch`, not just the tail
    /// one). Only applies to proc bodies.
    ///
    /// The key is the plain-return encoding `(code 0, level 1)`: C's default
    /// `-level` is 1, so `(0, 0)` is not a plain return at all — it is
    /// "push the result and fall through".
    pub fn fold_tail_return_to_done(&mut self) {
        if !self.is_proc || self.instructions.is_empty() {
            return;
        }
        let last = self.instructions.last().unwrap();
        if last.op == Op::RETURN_IMM && last.operands == [Operand::Imm(0), Operand::Imm(1)] {
            let n = self.instructions.len();
            self.instructions[n - 1] = Instruction::new(Op::DONE, vec![]);
        }
    }

    /// Remove `startCommand` markers whose continuation is the immediately
    /// following instruction.
    ///
    /// Such a marker owns no executable bytecode. It can remain after CFG
    /// optimisation consumes an explicitly delimited command region; keeping
    /// it would turn a command-table epoch change into a replay of source that
    /// has already completed. Strip it before layout while labels still name
    /// instruction indices, then shift every label past the removed marker.
    pub fn strip_empty_start_cmd(&mut self) {
        let is_empty = |(at, instruction): (usize, &Instruction)| {
            let target = match instruction.operands.first() {
                Some(Operand::Label(label)) => self.label_positions.get(label),
                Some(Operand::Imm(_)) | None => None,
            };
            (instruction.op == Op::START_CMD && target == Some(&(at + 1))).then_some(at)
        };
        let empty: Vec<usize> = self
            .instructions
            .iter()
            .enumerate()
            .filter_map(is_empty)
            .collect();
        self.remove_instructions(&empty);
    }

    /// Compile without `startCommand` markers the script or procedure body
    /// that has no [hazard](COMPACTION_HAZARDS), where the release does
    /// ([`TclVersion::compacts_hazard_free_bytecode`]).
    ///
    /// [`TclVersion::compacts_hazard_free_bytecode`]: tcl_dialect::TclVersion::compacts_hazard_free_bytecode
    pub fn strip_unused_start_cmd(&mut self) {
        if self.vm_release().compacts_hazard_free_bytecode() && self.compacts_without_hazards() {
            self.remove_start_cmds(|_| true);
            self.drop_unreached_done();
            self.renumber_temporaries();
        }
    }

    /// Drop the body's own `done` behind the one a final `return` compiled to,
    /// which no `startCommand` continues at any more.
    fn drop_unreached_done(&mut self) {
        let end = self.instructions.len();
        if let [.., first, last] = self.instructions.as_slice()
            && first.op == Op::DONE
            && last.op == Op::DONE
            && !self.jump_targets().contains(&(end - 1))
        {
            self.instructions.pop();
        }
    }

    /// Blank the code behind a `done` up to the next instruction something
    /// continues at, a `nop` per byte, as `TrimUnreachable` of `tclOptimize.c`
    /// does. `loop_labels` are where the loops of the body continue and end.
    /// Code that runs to the end of the body stays.
    pub fn blank_unreached<'l>(&mut self, loop_labels: impl Iterator<Item = &'l str>) {
        let mut targets = self.jump_targets();
        targets.extend(loop_labels.filter_map(|label| self.label_positions.get(label).copied()));
        let total = self.instructions.len();
        let mut unreached = vec![false; total];
        let mut at = 0;
        while at < total {
            let done = self.instructions[at].op == Op::DONE;
            at += 1;
            if done {
                let end = (at..total).find(|index| targets.contains(index));
                if let Some(end) = end {
                    unreached[at..end].fill(true);
                    at = end;
                }
            }
        }
        if !unreached.contains(&true) {
            return;
        }
        let encoding = self.operand_encoding();
        let mut blanked = Vec::with_capacity(total);
        let mut moved = Vec::with_capacity(total + 1);
        for (instruction, unreached) in std::mem::take(&mut self.instructions)
            .into_iter()
            .zip(unreached)
        {
            moved.push(blanked.len());
            if unreached {
                let size = instruction.op.encoded_size(encoding);
                blanked.extend((0..size).map(|_| Instruction::new(Op::NOP, vec![])));
            } else {
                blanked.push(instruction);
            }
        }
        moved.push(blanked.len());
        for position in self.label_positions.values_mut() {
            *position = moved.get(*position).copied().unwrap_or(blanked.len());
        }
        self.instructions = blanked;
    }

    /// The instructions that a jump, a `startCommand` or a caught error
    /// continues at.
    fn jump_targets(&self) -> std::collections::HashSet<usize> {
        self.instructions
            .iter()
            .flat_map(|instruction| {
                let operands = instruction
                    .operands
                    .iter()
                    .filter_map(|operand| match operand {
                        Operand::Label(label) => Some(label),
                        Operand::Imm(_) => None,
                    });
                operands.chain(&instruction.catch_target).chain(
                    instruction
                        .jump_table
                        .iter()
                        .flat_map(|table| table.values()),
                )
            })
            .filter_map(|label| self.label_positions.get(label).copied())
            .collect()
    }

    /// C compacts a procedure body by compiling it again over the locals the
    /// first compile made, where a named one is found and each of the
    /// compiler's own is made anew behind them.
    fn renumber_temporaries(&mut self) {
        let renumbered = self.lvt.renew_synthetic();
        for instruction in &mut self.instructions {
            let Some(at) = instruction.op.slot_operand() else {
                continue;
            };
            if let Some(Operand::Imm(slot)) = instruction.operands.get_mut(at)
                && let Some(&(_, renewed)) = renumbered
                    .iter()
                    .find(|&&(old, _)| i32::try_from(old) == Ok(*slot))
            {
                *slot = i32::try_from(renewed).expect("a local's slot fits in i32");
            }
        }
    }

    /// C's `IsCompactibleCompileEnv`: a procedure of the `::tcl` namespace
    /// always compacts; any other body compacts when none of its
    /// instructions is a [hazard](COMPACTION_HAZARDS).
    fn compacts_without_hazards(&self) -> bool {
        let namespace = self.resolution_namespace();
        (self.is_proc && (namespace == "::tcl" || namespace.starts_with("::tcl::")))
            || !self
                .instructions
                .iter()
                .any(|instruction| COMPACTION_HAZARDS.contains(&instruction.op))
    }

    /// Remove every `startCommand` `remove` accepts, shifting the labels past
    /// it.
    fn remove_start_cmds(&mut self, remove: impl Fn(&Instruction) -> bool) {
        let removed: Vec<usize> = self
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| instruction.op == Op::START_CMD && remove(instruction))
            .map(|(at, _)| at)
            .collect();
        for &at in &removed {
            if let Some(Operand::Label(end)) = self.instructions[at].operands.first().cloned()
                && let Some(first) = self.instructions.get_mut(at + 1)
            {
                first.command_end = Some(end);
            }
        }
        self.remove_instructions(&removed);
    }

    /// Remove the instructions at the ascending indices `removed` in one pass,
    /// and shift the labels past each.
    fn remove_instructions(&mut self, removed: &[usize]) {
        if removed.is_empty() {
            return;
        }
        let mut at = 0;
        let mut next = removed.iter().copied().peekable();
        self.instructions.retain(|_| {
            let keep = next.next_if_eq(&at).is_none();
            at += 1;
            keep
        });
        for pos in self.label_positions.values_mut() {
            *pos -= removed.partition_point(|at| at < pos);
        }
    }

    /// Remove the `startCommand` of each command left to a generic invoke: C
    /// marks only the commands it compiles, and an invoke looks its command
    /// up as it runs.
    pub fn strip_invoked_start_cmds(&mut self) {
        self.remove_start_cmds(|instruction| instruction.comment == SC_GENERIC_TAG);
    }

    /// Strip the internal tags that the passes before this one read from
    /// comments.
    pub fn strip_nodedup_tags(&mut self) {
        for instr in &mut self.instructions {
            if instr.comment.contains(NO_DEDUP_TAG) {
                instr.comment = instr.comment.replace(NO_DEDUP_TAG, "");
            } else if instr.comment == CATCH_RESULT_TAG {
                instr.comment.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::CodegenCtx;
    use tcl_bytecode::SourceCommandBoundary;
    use tcl_dialect::TclVersion;
    use tcl_registry::CommandRegistry;

    /// A context compiling for `release`'s profile.
    fn ctx_on(registry: &CommandRegistry, is_proc: bool, release: TclVersion) -> CodegenCtx<'_> {
        let mut ctx = CodegenCtx::new(is_proc, &[], registry);
        ctx.dialect = Some(
            tcl_registry::model::ingress::resolve_environment(release.dialect_name())
                .analyser_profile(),
        );
        ctx
    }

    /// From 8.6 a body with no compaction hazard keeps no `startCommand`, a
    /// nested replay marker included; one hazard keeps every marker.
    #[test]
    fn strip_unused_start_cmd_compacts_a_hazard_free_body_from_8_6() {
        for is_proc in [false, true] {
            for (hazard, kept) in [(None, 0), (Some(Op::INVOKE_STK1), 2)] {
                let registry = CommandRegistry::build_default();
                let mut ctx = ctx_on(&registry, is_proc, TclVersion::V8_6);
                for _ in 0..2 {
                    ctx.emit(
                        Op::START_CMD,
                        vec![Operand::Label("end_0".into()), Operand::Imm(1)],
                    );
                    ctx.push_lit("a");
                    ctx.emit(Op::POP, vec![]);
                }
                ctx.instructions[2].source_command_boundary = SourceCommandBoundary::InlineReplay;
                if let Some(op) = hazard {
                    ctx.push_lit("cmd");
                    ctx.emit(op, vec![Operand::Imm(1)]);
                }
                ctx.emit(Op::DONE, vec![]);
                ctx.strip_unused_start_cmd();
                let markers = ctx
                    .instructions
                    .iter()
                    .filter(|i| i.op == Op::START_CMD)
                    .count();
                assert_eq!(markers, kept, "proc {is_proc}, hazard {hazard:?}");
            }
        }
    }

    #[test]
    fn remove_trailing_pop_basic() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.push_lit("");
        ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
        ctx.fold_tail_return_to_done();
        assert_eq!(ctx.instructions.last().unwrap().op, Op::DONE);
    }

    /// `error msg` compiles to `returnImm 1 0` (`TclCompileErrorCmd`), which is
    /// not a plain return and must survive the fold.
    #[test]
    fn fold_tail_return_non_zero_preserved() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.push_lit("");
        ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(0)]);
        ctx.fold_tail_return_to_done();
        assert_eq!(ctx.instructions.last().unwrap().op, Op::RETURN_IMM);
    }

    #[test]
    fn fold_tail_return_toplevel_noop() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry); // not proc
        ctx.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
        ctx.fold_tail_return_to_done();
        // Top-level — not changed
        assert_eq!(ctx.instructions.last().unwrap().op, Op::RETURN_IMM);
    }

    #[test]
    fn strip_empty_start_cmd_removes_zero_width_replay_range() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        assert_eq!(ctx.label_positions["empty_end"], 1);
        assert_eq!(ctx.label_positions["live_end"], 3);
    }

    #[test]
    fn strip_unused_start_cmd_keeps_every_marker_before_8_6() {
        let registry = CommandRegistry::build_default();
        for is_proc in [false, true] {
            let mut ctx = ctx_on(&registry, is_proc, TclVersion::V8_5);
            ctx.emit(
                Op::START_CMD,
                vec![Operand::Label("end_0".into()), Operand::Imm(1)],
            );
            ctx.push_lit("42");
            ctx.emit(Op::DONE, vec![]);
            ctx.strip_unused_start_cmd();
            assert_eq!(ctx.instructions.len(), 3);
        }
    }

    #[test]
    fn fixup_top_level_removes_generic_tagged() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        // Tagged as generic
        let mut sc = Instruction::new(
            Op::START_CMD,
            vec![Operand::Label("end_0".into()), Operand::Imm(1)],
        );
        sc.comment = SC_GENERIC_TAG.to_owned();
        ctx.instructions.push(sc);
        ctx.push_lit("cmd");
        ctx.emit(Op::INVOKE_STK1, vec![Operand::Imm(1)]);
        ctx.emit(Op::DONE, vec![]);
        let n = ctx.instructions.len();
        ctx.strip_invoked_start_cmds();
        assert_eq!(ctx.instructions.len(), n - 1);
    }

    #[test]
    fn fold_const_push_pop_nops_basic() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.push_lit("42");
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
    fn strip_nodedup_tags_basic() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.push_lit_no_dedup("x");
        assert!(ctx.instructions[0].comment.contains(NO_DEDUP_TAG));
        ctx.strip_nodedup_tags();
        assert!(!ctx.instructions[0].comment.contains(NO_DEDUP_TAG));
    }
}
