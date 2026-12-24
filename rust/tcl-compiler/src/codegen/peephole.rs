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

use super::statements::{NO_DEDUP_TAG, SC_GENERIC_TAG};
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
        // Don't strip pop after reverse — it's part of catch epilogue.
        if n >= 3 && self.instructions[n - 3].op == Op::REVERSE {
            return;
        }
        // Nor after `reverse; store <resultVar>` — the same epilogue pop with
        // the result variable stored, left by a `catch … var` that ends an
        // `if` arm (the arm already took back the statement pop).
        if n >= 4
            && self.instructions[n - 4].op == Op::REVERSE
            && !matches!(self.instructions[n - 3].op, Op::POP | Op::RETURN_STK)
        {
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

    /// Replace `push1 N; pop` with a `nop` per byte they took (3, or 6
    /// under Tcl 9.1's 5-byte `push`).
    ///
    /// tclsh constant-folds `expr` commands that aren't the script's
    /// last statement into those nops.  Skip pairs inside a `startCommand`
    /// wrapper — tclsh keeps those so the epoch check spans a real
    /// instruction sequence.
    pub fn fold_const_push_pop_nops(&mut self) {
        let mut i = 0;
        while i + 1 < self.instructions.len() {
            let after_start_cmd = i > 0 && self.instructions[i - 1].op == Op::START_CMD;
            // The empty-string result of a declaration command folds to nops:
            // `unset`/`variable` leave it directly after their op, while
            // `global`/`upvar` leave it after the `pop` that discards the
            // reused namespace/level reference (… nsupvar|upvar ; pop ; push "" ; pop).
            let after_unset = (i > 0
                && matches!(
                    self.instructions[i - 1].op,
                    Op::UNSET_STK | Op::UNSET_SCALAR | Op::UNSET_ARRAY
                ))
                || (i >= 2
                    && self.instructions[i - 1].op == Op::POP
                    && matches!(self.instructions[i - 2].op, Op::UPVAR | Op::NSUPVAR));
            if self.instructions[i].op == Op::PUSH1
                && self.instructions[i + 1].op == Op::POP
                && (self.instructions[i].comment != "\"\"" || after_unset)
                && !self.instructions[i].no_fold
                && !after_start_cmd
            {
                let blanked = self.blanked_push_pop_len();
                self.instructions.splice(
                    i..i + 2,
                    std::iter::repeat_with(|| Instruction::new(Op::NOP, vec![])).take(blanked),
                );
                // Shift labels past the insertion point.
                for pos in self.label_positions.values_mut() {
                    if *pos > i + 1 {
                        *pos += blanked - 2;
                    }
                }
                i += blanked;
            } else {
                i += 1;
            }
        }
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
        let mut i = 0;
        while i < self.instructions.len() {
            let is_empty = self.instructions[i].op == Op::START_CMD
                && self.instructions[i]
                    .operands
                    .first()
                    .and_then(|operand| match operand {
                        Operand::Label(label) => self.label_positions.get(label),
                        Operand::Imm(_) => None,
                    })
                    .is_some_and(|&target| target == i + 1);
            if is_empty {
                self.instructions.remove(i);
                for pos in self.label_positions.values_mut() {
                    if *pos > i {
                        *pos -= 1;
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    /// Strip `startCommand` markers from bytecode that cannot need them.
    ///
    /// From 8.6 this is C's compaction pass: a script or procedure body with
    /// no [hazard](COMPACTION_HAZARDS) compiles with no marker at all
    /// ([`TclVersion::compacts_hazard_free_bytecode`]). Earlier releases mark
    /// every compiled command; there only a top-level script with no generic
    /// invoke loses its source markers, keeping nested inline replay
    /// boundaries.
    ///
    /// [`TclVersion::compacts_hazard_free_bytecode`]: tcl_dialect::TclVersion::compacts_hazard_free_bytecode
    pub fn strip_unused_start_cmd(&mut self) {
        if self.vm_release().compacts_hazard_free_bytecode() {
            if self.compacts_without_hazards() {
                self.remove_start_cmds(|_| true);
            }
            return;
        }
        if self.is_proc {
            return;
        }
        let generic_ops = [
            Op::INVOKE_STK1,
            Op::INVOKE_STK4,
            Op::INVOKE_EXPANDED,
            Op::INVOKE_REPLACE,
        ];
        let replaced_ops = [Op::UPVAR, Op::NSUPVAR];

        // A `returnImm` that is *not* the plain `(code 0, level 1)` return stands
        // in for a non-trivial `return`/`error`/`syntax` (which tclsh reaches via
        // a generic invoke). Keyed on the plain-return encoding, not `(0, 0)`:
        // C's default `-level` is 1.
        let has_generic = self.instructions.iter().any(|i| {
            generic_ops.contains(&i.op)
                || replaced_ops.contains(&i.op)
                || (i.op == Op::RETURN_IMM && i.operands != [Operand::Imm(0), Operand::Imm(1)])
        });

        if has_generic {
            return;
        }

        // No generic invokes — strip the C-parity source markers, but retain
        // nested inline replay boundaries. A specialised operation earlier in
        // the same command may run a variable trace that mutates the command
        // table; the replay marker is then the only thing preventing a later
        // constant-folded substitution from executing stale builtin semantics.
        self.remove_start_cmds(|instruction| {
            !instruction.source_command_boundary.is_inline_replay()
        });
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
        let mut i = 0;
        while i < self.instructions.len() {
            if self.instructions[i].op == Op::START_CMD && remove(&self.instructions[i]) {
                self.instructions.remove(i);
                for pos in self.label_positions.values_mut() {
                    if *pos > i {
                        *pos -= 1;
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    /// Remove `startCommand` for generic invoke commands in top-level.
    ///
    /// In top-level compilation, Tcl 9.0 only wraps *compiled* commands
    /// with `startCommand`.  Commands that fall through to `invokeStk`
    /// never get `startCommand`.
    pub fn fixup_top_level_start_cmd(&mut self) {
        if self.is_proc {
            return;
        }

        // Collect indices of all generic-tagged startCommand instructions.
        let to_remove: Vec<usize> = self
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instr)| instr.op == Op::START_CMD && instr.comment == SC_GENERIC_TAG)
            .map(|(i, _)| i)
            .collect();

        if to_remove.is_empty() {
            return;
        }

        // Remove in reverse order so earlier indices stay valid.
        for &idx in to_remove.iter().rev() {
            self.instructions.remove(idx);
            for pos in self.label_positions.values_mut() {
                if *pos > idx {
                    *pos -= 1;
                }
            }
        }
    }

    /// Strip internal no-dedup tags from comments.
    pub fn strip_nodedup_tags(&mut self) {
        for instr in &mut self.instructions {
            if instr.comment.contains(NO_DEDUP_TAG) {
                instr.comment = instr.comment.replace(NO_DEDUP_TAG, "");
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
    fn strip_unused_start_cmd_no_generic() {
        let registry = CommandRegistry::build_default();
        let mut ctx = ctx_on(&registry, false, TclVersion::V8_5);
        ctx.emit(
            Op::START_CMD,
            vec![Operand::Label("end_0".into()), Operand::Imm(1)],
        );
        ctx.push_lit("42");
        ctx.emit(Op::DONE, vec![]);
        assert_eq!(ctx.instructions.len(), 3);
        ctx.strip_unused_start_cmd();
        // startCommand removed since no generic invoke
        assert_eq!(ctx.instructions.len(), 2);
        assert!(!ctx.instructions.iter().any(|i| i.op == Op::START_CMD));
    }

    #[test]
    fn strip_unused_start_cmd_preserves_inline_replay_without_generic_invoke() {
        let registry = CommandRegistry::build_default();
        let mut ctx = ctx_on(&registry, false, TclVersion::V8_5);
        let mut replay = Instruction::new(
            Op::START_CMD,
            vec![Operand::Label("end_0".into()), Operand::Imm(1)],
        );
        replay.source_cmd_text = "list a b".to_owned();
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
        let registry = CommandRegistry::build_default();
        let mut ctx = ctx_on(&registry, false, TclVersion::V8_5);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = ctx_on(&registry, false, TclVersion::V8_5);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = ctx_on(&registry, false, TclVersion::V8_5);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = ctx_on(&registry, true, TclVersion::V8_5); // proc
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
        ctx.fixup_top_level_start_cmd();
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
