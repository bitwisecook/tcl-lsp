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

//! Instruction layout and jump-size optimisation.
//!
//! Assigns byte offsets to instructions and resolves symbolic labels
//! to concrete offsets.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use crate::{Instruction, Op, Operand, OperandEncoding, SourceCommandBoundary};

/// Shrink narrow jumps whose relative offsets fit.
///
/// Each replacement can enable more replacements, up to `max_iters`
/// iterations. Tcl 9.1's wide jumps have one form.
pub fn optimise_jumps<S: BuildHasher>(
    instrs: &mut [Instruction],
    labels: &mut HashMap<String, usize, S>,
    max_iters: u32,
    encoding: OperandEncoding,
) {
    if encoding == OperandEncoding::Wide {
        return;
    }
    let jump4_to_jump1: &[(Op, Op)] = &[
        (Op::JUMP4, Op::JUMP1),
        (Op::JUMP_TRUE4, Op::JUMP_TRUE1),
        (Op::JUMP_FALSE4, Op::JUMP_FALSE1),
    ];

    for _ in 0..max_iters {
        // Assign byte offsets
        let mut offset: i32 = 0;
        for instr in instrs.iter_mut() {
            instr.offset = offset;
            offset += i32::from(instr.op.size());
        }

        // Build label offset map
        let mut label_offsets: HashMap<&str, i32> = HashMap::new();
        for (label, &instr_idx) in labels.iter() {
            if instr_idx < instrs.len() {
                label_offsets.insert(label.as_str(), instrs[instr_idx].offset);
            } else {
                label_offsets.insert(label.as_str(), offset);
            }
        }

        let mut changed = false;
        for instr in instrs.iter_mut() {
            let short_op = jump4_to_jump1
                .iter()
                .find(|(long, _)| *long == instr.op)
                .map(|(_, short)| *short);
            let Some(short_op) = short_op else {
                continue;
            };

            let target_off = match instr.operands.first() {
                Some(Operand::Label(label)) => {
                    // Skip certain labels that should stay as jump4
                    if ["switch_", "proc_exit_", "try_"]
                        .iter()
                        .any(|prefix| label.starts_with(prefix))
                    {
                        continue;
                    }
                    if matches!(
                        instr.comment.as_str(),
                        "break" | "continue" | "dict_for"
                    ) {
                        continue;
                    }
                    match label_offsets.get(label.as_str()) {
                        Some(&off) => off,
                        None => continue,
                    }
                }
                Some(Operand::Imm(off)) => *off,
                None => continue,
            };

            let rel = target_off - instr.offset;
            if (-128..=127).contains(&rel) {
                instr.op = short_op;
                changed = true;
            }
        }

        if !changed {
            break;
        }
    }
}

fn labelled_target<S: BuildHasher>(
    instruction: &Instruction,
    labels: &HashMap<String, usize, S>,
) -> Option<usize> {
    let Operand::Label(label) = instruction.operands.first()? else {
        return None;
    };
    labels.get(label).copied()
}

fn advanced_target<S: BuildHasher>(
    instrs: &[Instruction],
    labels: &HashMap<String, usize, S>,
    origin: usize,
    mut target: usize,
    reaches: impl Fn(usize) -> bool,
) -> Option<usize> {
    let mut visited_jumps = HashSet::new();
    loop {
        let instruction = instrs.get(target)?;
        if target == origin {
            return None;
        }
        // A bytecode no-op can still reset a result or enter a replay region.
        if instruction.source_command_boundary != SourceCommandBoundary::None
            || instruction.completion_option_scope.is_some()
            || instruction.release_body_entry.is_some()
        {
            return Some(target);
        }
        let next = match instruction.op {
            Op::NOP => target + 1,
            Op::JUMP1 | Op::JUMP4 => {
                if !visited_jumps.insert(target) {
                    return None;
                }
                labelled_target(instruction, labels)?
            }
            _ => return Some(target),
        };
        if !reaches(next) {
            return Some(target);
        }
        target = next;
    }
}

/// Send each jump to where padding and unconditional jumps at its target
/// lead, as `tclOptimize.c`'s `AdvanceJumps` does. A jump keeps its size, so a
/// one-byte offset stops at the last target it reaches.
pub fn advance_jumps<S: BuildHasher>(
    instrs: &mut [Instruction],
    labels: &mut HashMap<String, usize, S>,
    encoding: OperandEncoding,
) {
    resolve_layout(instrs, labels, encoding);
    let redirects: Vec<_> = instrs
        .iter()
        .enumerate()
        .filter(|(_, instruction)| instruction.op.is_jump())
        .filter_map(|(index, instruction)| {
            let target = labelled_target(instruction, labels)?;
            let reaches = |target: usize| {
                encoding == OperandEncoding::Wide
                    || !matches!(
                        instruction.op,
                        Op::JUMP1 | Op::JUMP_TRUE1 | Op::JUMP_FALSE1
                    )
                    || instrs.get(target).is_some_and(|to| {
                        i8::try_from(to.offset - instruction.offset).is_ok()
                    })
            };
            let advanced = advanced_target(instrs, labels, index, target, reaches)?;
            (advanced != target).then_some((index, advanced))
        })
        .collect();
    for (index, destination) in redirects {
        // Other bytecode, including loop exits and START_CMD, can use the
        // original label as a continuation. Only redirect this jump.
        let mut label = format!("advanced_jump_{destination}");
        while labels
            .get(&label)
            .is_some_and(|&index| index != destination)
        {
            label.push('_');
        }
        labels.insert(label.clone(), destination);
        instrs[index].operands[0] = Operand::Label(label);
    }
}

/// Assign final byte offsets, each instruction sized under `encoding`, and
/// return label→offset mapping.
pub fn resolve_layout<S: BuildHasher>(
    instrs: &mut [Instruction],
    labels: &HashMap<String, usize, S>,
    encoding: OperandEncoding,
) -> HashMap<String, usize> {
    let mut offset: i32 = 0;
    for instr in instrs.iter_mut() {
        instr.offset = offset;
        offset += i32::from(instr.op.encoded_size(encoding));
    }

    let mut label_offsets = HashMap::new();
    for (label, &instr_idx) in labels {
        let raw_offset = if instr_idx < instrs.len() {
            instrs[instr_idx].offset
        } else {
            offset
        };
        label_offsets.insert(
            label.clone(),
            usize::try_from(raw_offset).expect("bytecode offsets are non-negative"),
        );
    }
    label_offsets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Instruction, Op, Operand, OperandEncoding};

    #[test]
    fn resolve_layout_basic() {
        let mut instrs = vec![
            Instruction::new(Op::PUSH1, vec![Operand::Imm(0)]), // 2 bytes
            Instruction::new(Op::PUSH1, vec![Operand::Imm(1)]), // 2 bytes
            Instruction::new(Op::ADD, vec![]),                  // 1 byte
            Instruction::new(Op::DONE, vec![]),                 // 1 byte
        ];
        let mut labels = HashMap::new();
        labels.insert("end".to_string(), 3usize);

        let offsets = resolve_layout(&mut instrs, &labels, OperandEncoding::Narrow);
        assert_eq!(instrs[0].offset, 0);
        assert_eq!(instrs[1].offset, 2);
        assert_eq!(instrs[2].offset, 4);
        assert_eq!(instrs[3].offset, 5);
        assert_eq!(offsets["end"], 5);
    }

    #[test]
    fn resolve_layout_past_end() {
        let mut instrs = vec![
            Instruction::new(Op::DONE, vec![]), // 1 byte
        ];
        let mut labels = HashMap::new();
        labels.insert("after_end".to_string(), 1usize); // past last instruction

        let offsets = resolve_layout(&mut instrs, &labels, OperandEncoding::Narrow);
        assert_eq!(offsets["after_end"], 1);
    }

    #[test]
    fn optimise_jumps_shrinks() {
        let mut instrs = vec![
            Instruction::new(Op::PUSH1, vec![Operand::Imm(0)]), // 2
            Instruction::new(Op::JUMP_FALSE4, vec![Operand::Label("L".into())]), // 5
            Instruction::new(Op::PUSH1, vec![Operand::Imm(1)]), // 2
            Instruction::new(Op::DONE, vec![]),                 // 1, offset=9
        ];
        let mut labels = HashMap::new();
        labels.insert("L".to_string(), 3usize);

        optimise_jumps(&mut instrs, &mut labels, 10, OperandEncoding::Narrow);
        // Relative offset is small enough for jump1
        assert_eq!(instrs[1].op, Op::JUMP_FALSE1);
    }

    #[test]
    fn optimise_jumps_preserves_switch_labels() {
        let mut instrs = vec![
            Instruction::new(Op::PUSH1, vec![Operand::Imm(0)]),
            Instruction::new(Op::JUMP4, vec![Operand::Label("switch_arm".into())]),
            Instruction::new(Op::DONE, vec![]),
        ];
        let mut labels = HashMap::new();
        labels.insert("switch_arm".to_string(), 2usize);

        optimise_jumps(&mut instrs, &mut labels, 10, OperandEncoding::Narrow);
        // switch_ labels should NOT be shortened
        assert_eq!(instrs[1].op, Op::JUMP4);
    }

    #[test]
    fn wide_layout_sizes_by_tcl_9_1_forms_and_keeps_long_jumps() {
        let mut instrs = vec![
            Instruction::new(Op::PUSH1, vec![Operand::Imm(0)]),
            Instruction::new(Op::JUMP_FALSE4, vec![Operand::Label("L".into())]),
            Instruction::new(Op::INCR_SCALAR1_IMM, vec![Operand::Imm(0), Operand::Imm(1)]),
            Instruction::new(Op::DONE, vec![]),
        ];
        let mut labels = HashMap::new();
        labels.insert("L".to_string(), 3usize);

        advance_jumps(&mut instrs, &mut labels, OperandEncoding::Wide);
        let offsets = resolve_layout(&mut instrs, &labels, OperandEncoding::Wide);
        assert_eq!(instrs[1].op, Op::JUMP_FALSE4);
        let pcs: Vec<i32> = instrs.iter().map(|i| i.offset).collect();
        assert_eq!(pcs, [0, 5, 10, 16]);
        assert_eq!(offsets["L"], 16);
    }

    #[test]
    fn wide_jump_threading_preserves_shared_labels_and_replay_boundaries() {
        let instructions = vec![
            Instruction::new(Op::JUMP_TRUE4, vec![Operand::Label("padding".into())]),
            Instruction::new(Op::NOP, vec![]),
            Instruction::new(Op::JUMP4, vec![Operand::Label("end".into())]),
            Instruction::new(Op::DONE, vec![]),
        ];
        let labels = HashMap::from([("padding".into(), 1), ("end".into(), 3)]);
        for (boundary, destination) in [
            (SourceCommandBoundary::None, 3),
            (SourceCommandBoundary::Start, 2),
        ] {
            let mut instructions = instructions.clone();
            let mut labels = labels.clone();
            instructions[2].source_command_boundary = boundary;
            advance_jumps(&mut instructions, &mut labels, OperandEncoding::Wide);
            assert_eq!(
                labelled_target(&instructions[0], &labels),
                Some(destination)
            );
            assert_eq!(labels["padding"], 1);
        }
    }

    /// A one-byte jump stops short of a target past its reach.
    #[test]
    fn a_short_jump_advances_only_as_far_as_it_reaches() {
        for (padding, target) in [(10, 13), (130, 2)] {
            let jump = |op, label: &str| Instruction::new(op, vec![Operand::Label(label.into())]);
            let mut instructions = vec![
                jump(Op::JUMP1, "near"),
                Instruction::new(Op::POP, vec![]),
                jump(Op::JUMP4, "far"),
            ];
            instructions.extend((0..padding).map(|_| Instruction::new(Op::POP, vec![])));
            instructions.push(Instruction::new(Op::DONE, vec![]));
            let mut labels = HashMap::from([("near".into(), 2), ("far".into(), 3 + padding)]);
            advance_jumps(&mut instructions, &mut labels, OperandEncoding::Narrow);
            assert_eq!(labelled_target(&instructions[0], &labels), Some(target));
        }
    }

    #[test]
    fn wide_jump_threading_keeps_the_entry_to_a_jump_cycle() {
        let mut instructions = vec![
            Instruction::new(Op::JUMP_TRUE4, vec![Operand::Label("padding".into())]),
            Instruction::new(Op::NOP, vec![]),
            Instruction::new(Op::JUMP4, vec![Operand::Label("padding".into())]),
        ];
        let mut labels = HashMap::from([("padding".into(), 1)]);
        advance_jumps(&mut instructions, &mut labels, OperandEncoding::Wide);
        assert_eq!(labelled_target(&instructions[0], &labels), Some(1));
        assert_eq!(labelled_target(&instructions[2], &labels), Some(1));
    }
}
