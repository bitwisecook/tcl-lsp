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

//! Match observed mnemonic streams to the deployed handler's instruction map.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tcl_compiler::cfg_layout::assign_lanes;

use super::{Counter, Frame, Replay};

const OPCODES: &str = include_str!(
    "../../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/tmm-opcodes.json"
);
const MAX_CODE: usize = 16_384;
const MAX_RECORDS: usize = 4_096;
const MAX_STATES: usize = 128;

#[derive(Deserialize)]
struct Record {
    code_hex: String,
    source_hex: String,
    command_count: usize,
    #[serde(default)]
    literal_hex: Option<Vec<String>>,
    command_map_hex: String,
    command_map_offsets: [usize; 4],
}

#[derive(Deserialize)]
struct Table {
    instructions: Vec<Opcode>,
    build: String,
}

#[derive(Deserialize)]
struct Opcode {
    #[serde(rename = "opcode")]
    byte: u8,
    mnemonic: String,
    size: usize,
    operands: Vec<OperandKind>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum OperandKind {
    Int1,
    Int4,
    Uint1,
    Uint4,
}

#[derive(Serialize)]
struct Operand {
    kind: OperandKind,
    value: i64,
}

impl OperandKind {
    fn read(self, bytes: &mut &[u8]) -> Option<Operand> {
        let value = match self {
            Self::Int1 | Self::Uint1 => {
                let (byte, rest) = bytes.split_first()?;
                *bytes = rest;
                match self {
                    Self::Int1 => i64::from(i8::from_be_bytes([*byte])),
                    _ => i64::from(*byte),
                }
            }
            Self::Int4 | Self::Uint4 => {
                let (word, rest) = bytes.split_first_chunk::<4>()?;
                *bytes = rest;
                match self {
                    Self::Int4 => i64::from(i32::from_be_bytes(*word)),
                    _ => i64::from(u32::from_be_bytes(*word)),
                }
            }
        };
        Some(Operand { kind: self, value })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BytecodeError {
    #[error("invalid bytecode record: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid bytecode or command map")]
    Invalid,
}

#[derive(Serialize)]
pub struct Attribution {
    #[serde(flatten)]
    pub disassembly: Disassembly,
    pub replay_unsupported: Vec<String>,
    pub exact: usize,
    pub ambiguous: usize,
    pub unmatched: usize,
    pub incomplete: usize,
    pub lines: Vec<SourceCount>,
    pub branches: Vec<BranchCount>,
}

#[derive(Serialize)]
pub struct Disassembly {
    pub build: String,
    pub handler_source: String,
    pub handler_source_sha256: String,
    literal_hex: Option<Vec<String>>,
    instructions: Vec<InstructionRow>,
    control_flow: ControlFlow,
}

#[derive(Serialize)]
struct ControlFlow {
    blocks: Vec<BasicBlock>,
    edges: Vec<FlowEdge>,
}

#[derive(Serialize)]
struct BasicBlock {
    #[serde(rename = "start_pc")]
    start: usize,
    #[serde(rename = "end_pc")]
    end: usize,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum EdgeKind {
    Taken,
    Fallthrough,
    Goto,
}

#[derive(Serialize)]
struct FlowEdge {
    from_pc: usize,
    to_pc: usize,
    kind: EdgeKind,
    lane: usize,
}

#[derive(Serialize)]
struct InstructionRow {
    pc: usize,
    opcode: u8,
    mnemonic: String,
    operand_hex: String,
    operands: Vec<Operand>,
    literal_index: Option<usize>,
    target_pc: Option<usize>,
    fallthrough_pc: Option<usize>,
    source: Option<SourceRange>,
    executions: Option<Counter>,
}

#[derive(Clone, Copy, Serialize)]
struct SourceRange {
    start_byte: usize,
    end_byte: usize,
    start_line: usize,
    end_line: usize,
}

#[derive(Serialize)]
pub struct SourceCount {
    pub line: usize,
    pub instructions: Counter,
}

#[derive(Serialize)]
pub struct BranchCount {
    pub pc: usize,
    pub line: Option<usize>,
    pub target_pc: usize,
    pub fallthrough_pc: usize,
    pub taken: Counter,
    pub fallthrough: Counter,
}

#[derive(Clone, Copy)]
enum Control {
    Next,
    Done,
    Jump(usize),
    Branch(usize),
    Unsupported,
}

struct Instruction {
    opcode: u8,
    mnemonic: String,
    operand_hex: String,
    operands: Vec<Operand>,
    literal_index: Option<usize>,
    next: usize,
    source: Option<SourceRange>,
    control: Control,
}

/// Decode a captured BIG-IP 21.1.0.1 handler without a trace.
///
/// # Errors
/// Rejects malformed records and unknown instruction encodings.
pub fn disassemble(bytecode: &str) -> Result<Disassembly, BytecodeError> {
    let (mut output, map) = load(bytecode)?;
    output.instructions = instruction_rows(map, None);
    Ok(output)
}

fn load(bytecode: &str) -> Result<(Disassembly, BTreeMap<usize, Instruction>), BytecodeError> {
    let record: Record = serde_json::from_str(bytecode)?;
    let table: Table = serde_json::from_str(OPCODES)?;
    let source = hex::decode(&record.source_hex).map_err(|_| BytecodeError::Invalid)?;
    let handler_source = String::from_utf8(source).map_err(|_| BytecodeError::Invalid)?;
    let instructions = decode(&record, &handler_source, &table)?;
    let output = Disassembly {
        build: table.build,
        handler_source_sha256: hex::encode(Sha256::digest(&handler_source)),
        handler_source,
        literal_hex: record.literal_hex,
        instructions: Vec::new(),
        control_flow: control_flow(&instructions),
    };
    Ok((output, instructions))
}

/// Compute handler-relative line counts and branch choices for an imported
/// BIG-IP 21.1.0.1 handler. The caller pairs matching deployed evidence.
///
/// # Errors
/// Rejects malformed records and unknown instruction encodings.
pub fn attribute(replay: &Replay, bytecode: &str) -> Result<Attribution, BytecodeError> {
    let (disassembly, map) = load(bytecode)?;
    let mut output = Attribution {
        disassembly,
        replay_unsupported: map
            .values()
            .filter(|inst| matches!(inst.control, Control::Unsupported))
            .map(|inst| inst.mnemonic.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        exact: 0,
        ambiguous: 0,
        unmatched: 0,
        incomplete: replay.incomplete_events,
        lines: Vec::new(),
        branches: Vec::new(),
    };
    if !output.replay_unsupported.is_empty() {
        output.disassembly.instructions = instruction_rows(map, None);
        return Ok(output);
    }
    let executions = count_paths(replay, &map, &mut output)?;
    output.disassembly.instructions =
        instruction_rows(map, (output.exact > 0).then_some(&executions));
    Ok(output)
}

fn count_paths(
    replay: &Replay,
    map: &BTreeMap<usize, Instruction>,
    output: &mut Attribution,
) -> Result<BTreeMap<usize, u64>, BytecodeError> {
    let mut executions = BTreeMap::<_, u64>::new();
    let mut lines = BTreeMap::<_, u64>::new();
    let mut branches = BTreeMap::<_, [u64; 2]>::new();
    let (mut groups, outside_vm, vm_counts) = group_occurrences(replay)?;
    let gaps: BTreeSet<_> = replay
        .malformed_lines
        .iter()
        .chain(&replay.capture_notices)
        .copied()
        .collect();
    for id in &replay.complete_events {
        let frame = replay.frames.get(*id).ok_or(BytecodeError::Invalid)?;
        let end = frame.last_line.ok_or(BytecodeError::Invalid)?;
        let from = frame.first_line.min(end);
        let to = frame.first_line.max(end);
        if gaps.range(from..=to).next().is_some() {
            output.incomplete += 1;
            continue;
        }
        if outside_vm.contains(id) || vm_counts.get(id) != Some(&1) {
            output.unmatched += 1;
            continue;
        }
        let records = groups.remove(id).unwrap_or_default();
        match follow(map, &records) {
            Outcome::Exact(path) => {
                output.exact += 1;
                for step in path {
                    *executions.entry(step.pc).or_default() += 1;
                    if let Some(source) = map[&step.pc].source {
                        *lines.entry(source.start_line).or_default() += 1;
                    }
                    if let Some(taken) = step.taken {
                        branches.entry(step.pc).or_default()[usize::from(taken)] += 1;
                    }
                }
            }
            Outcome::Ambiguous => output.ambiguous += 1,
            Outcome::Unmatched => output.unmatched += 1,
        }
    }
    output.lines = lines
        .into_iter()
        .map(|(line, count)| SourceCount {
            line,
            instructions: Counter(count),
        })
        .collect();
    output.branches = branches
        .into_iter()
        .filter_map(|(pc, [fallthrough, taken])| {
            let instruction = &map[&pc];
            let Control::Branch(target_pc) = instruction.control else {
                return None;
            };
            Some(BranchCount {
                pc,
                line: instruction.source.map(|source| source.start_line),
                target_pc,
                fallthrough_pc: instruction.next,
                taken: Counter(taken),
                fallthrough: Counter(fallthrough),
            })
        })
        .collect();
    Ok(executions)
}

fn control_flow(map: &BTreeMap<usize, Instruction>) -> ControlFlow {
    let mut starts = BTreeSet::from([0]);
    for inst in map.values() {
        match inst.control {
            Control::Jump(to) | Control::Branch(to) => {
                starts.insert(to);
            }
            _ => {}
        }
        if !matches!(inst.control, Control::Next) && map.contains_key(&inst.next) {
            starts.insert(inst.next);
        }
    }
    let starts: Vec<_> = starts.into_iter().collect();
    let mut blocks = Vec::new();
    let mut edges = Vec::new();
    for (index, &start_pc) in starts.iter().enumerate() {
        let next_block = starts.get(index + 1).copied();
        let (&end_pc, last) = map
            .range(start_pc..next_block.unwrap_or(usize::MAX))
            .next_back()
            .expect("block starts at a decoded instruction");
        blocks.push(BasicBlock {
            start: start_pc,
            end: end_pc,
        });
        let mut edge = |to_pc, kind| {
            edges.push(FlowEdge {
                from_pc: start_pc,
                to_pc,
                kind,
                lane: 0,
            });
        };
        match last.control {
            Control::Branch(to) => {
                edge(to, EdgeKind::Taken);
                if let Some(next) = next_block {
                    edge(next, EdgeKind::Fallthrough);
                }
            }
            Control::Jump(to) => edge(to, EdgeKind::Goto),
            Control::Next => {
                if let Some(next) = next_block {
                    edge(next, EdgeKind::Goto);
                }
            }
            Control::Done | Control::Unsupported => {}
        }
    }
    let spans: Vec<_> = edges
        .iter()
        .map(|edge| {
            (
                starts.binary_search(&edge.from_pc).unwrap(),
                starts.binary_search(&edge.to_pc).unwrap(),
            )
        })
        .collect();
    for (edge, lane) in edges.iter_mut().zip(assign_lanes(&spans)) {
        edge.lane = lane;
    }
    ControlFlow { blocks, edges }
}

fn instruction_rows(
    map: BTreeMap<usize, Instruction>,
    executions: Option<&BTreeMap<usize, u64>>,
) -> Vec<InstructionRow> {
    map.into_iter()
        .map(|(pc, inst)| InstructionRow {
            pc,
            opcode: inst.opcode,
            mnemonic: inst.mnemonic,
            operand_hex: inst.operand_hex,
            operands: inst.operands,
            literal_index: inst.literal_index,
            target_pc: match inst.control {
                Control::Branch(to) | Control::Jump(to) => Some(to),
                _ => None,
            },
            fallthrough_pc: matches!(inst.control, Control::Branch(_)).then_some(inst.next),
            source: inst.source,
            executions: executions.map(|counts| Counter(counts.get(&pc).copied().unwrap_or(0))),
        })
        .collect()
}

type Groups<'a> = (
    BTreeMap<usize, Vec<&'a str>>,
    BTreeSet<usize>,
    BTreeMap<usize, usize>,
);

fn group_occurrences(replay: &Replay) -> Result<Groups<'_>, BytecodeError> {
    let mut groups = BTreeMap::<usize, Vec<&str>>::new();
    let mut outside_vm = BTreeSet::new();
    let mut vm_counts = BTreeMap::new();
    let mut ancestry = Vec::with_capacity(replay.frames.len());
    for (id, frame) in replay.frames.iter().enumerate() {
        let (root, in_vm) = if let Some(parent) = frame.parent {
            *ancestry.get(parent).ok_or(BytecodeError::Invalid)?
        } else {
            (id, false)
        };
        let rule_vm = frame.frame == Frame::RuleVm;
        if rule_vm {
            *vm_counts.entry(root).or_default() += 1;
        }
        ancestry.push((root, in_vm || rule_vm));
    }
    for instruction in &replay.instructions {
        let &(root, in_vm) = ancestry
            .get(instruction.parent)
            .ok_or(BytecodeError::Invalid)?;
        if in_vm {
            groups.entry(root).or_default().push(&instruction.opcode);
        } else {
            outside_vm.insert(root);
        }
    }
    Ok((groups, outside_vm, vm_counts))
}

fn decode(
    record: &Record,
    source: &str,
    table: &Table,
) -> Result<BTreeMap<usize, Instruction>, BytecodeError> {
    let code = hex::decode(&record.code_hex).map_err(|_| BytecodeError::Invalid)?;
    if code.is_empty() || code.len() > MAX_CODE || record.command_count > MAX_CODE {
        return Err(BytecodeError::Invalid);
    }
    let ranges = command_map(record, source, code.len())?;
    let opcodes: BTreeMap<_, _> = table.instructions.iter().map(|op| (op.byte, op)).collect();
    let mut result = BTreeMap::new();
    let mut pc = 0;
    while pc < code.len() {
        let opcode = opcodes.get(&code[pc]).ok_or(BytecodeError::Invalid)?;
        let next = pc + opcode.size;
        let operand = code.get(pc + 1..next).ok_or(BytecodeError::Invalid)?;
        let mnemonic = opcode.mnemonic.as_str();
        let control = match mnemonic {
            "done" => Control::Done,
            "jump1" | "jump4" => Control::Jump(target(pc, operand)?),
            "jumpTrue1" | "jumpTrue4" | "jumpFalse1" | "jumpFalse4" => {
                Control::Branch(target(pc, operand)?)
            }
            "break" | "continue" | "foreach_start4" | "foreach_step4" | "beginCatch4"
            | "endCatch" | "evalStk" | "exprStk" => Control::Unsupported,
            _ => Control::Next,
        };
        let mut remaining = operand;
        let operands: Vec<_> = opcode
            .operands
            .iter()
            .map(|kind| kind.read(&mut remaining).ok_or(BytecodeError::Invalid))
            .collect::<Result<_, _>>()?;
        if !remaining.is_empty() {
            return Err(BytecodeError::Invalid);
        }
        let literal_index = if matches!(mnemonic, "push1" | "push4") {
            let index = usize::try_from(operands[0].value).map_err(|_| BytecodeError::Invalid)?;
            if record
                .literal_hex
                .as_ref()
                .is_some_and(|table| index >= table.len())
            {
                return Err(BytecodeError::Invalid);
            }
            Some(index)
        } else {
            None
        };
        let source = ranges
            .iter()
            .filter(|range| range.start <= pc && pc < range.end)
            .min_by_key(|range| {
                (
                    range.end - range.start,
                    range.source.end_byte - range.source.start_byte,
                )
            })
            .map(|range| range.source);
        result.insert(
            pc,
            Instruction {
                opcode: opcode.byte,
                mnemonic: mnemonic.into(),
                operand_hex: hex::encode(operand),
                operands,
                literal_index,
                next,
                source,
                control,
            },
        );
        pc = next;
    }
    if result.values().any(|inst| match inst.control {
        Control::Jump(to) | Control::Branch(to) => !result.contains_key(&to),
        _ => false,
    }) {
        return Err(BytecodeError::Invalid);
    }
    if ranges
        .iter()
        .any(|range| !result.contains_key(&range.start))
    {
        return Err(BytecodeError::Invalid);
    }
    Ok(result)
}

fn target(pc: usize, operand: &[u8]) -> Result<usize, BytecodeError> {
    let offset = match operand {
        [byte] => i32::from(i8::from_be_bytes([*byte])),
        [a, b, c, d] => i32::from_be_bytes([*a, *b, *c, *d]),
        _ => return Err(BytecodeError::Invalid),
    };
    pc.checked_add_signed(offset as isize)
        .ok_or(BytecodeError::Invalid)
}

struct Range {
    start: usize,
    end: usize,
    source: SourceRange,
}

fn command_map(record: &Record, source: &str, size: usize) -> Result<Vec<Range>, BytecodeError> {
    let data = hex::decode(&record.command_map_hex).map_err(|_| BytecodeError::Invalid)?;
    if record.command_map_offsets[0] != 0 {
        return Err(BytecodeError::Invalid);
    }
    let mut streams = Vec::new();
    let mut ends = record
        .command_map_offsets
        .into_iter()
        .skip(1)
        .chain([data.len()]);
    for (index, start) in record.command_map_offsets.iter().copied().enumerate() {
        let end = ends.next().ok_or(BytecodeError::Invalid)?;
        let bytes = data.get(start..end).ok_or(BytecodeError::Invalid)?;
        streams.push(stream(bytes, index == 2, record.command_count)?);
    }
    let mut pc = 0usize;
    let mut offset = 0usize;
    let newlines: Vec<_> = source
        .match_indices('\n')
        .map(|(offset, _)| offset)
        .collect();
    let mut ranges = Vec::new();
    for index in 0..record.command_count {
        pc = pc
            .checked_add(usize::try_from(streams[0][index]).map_err(|_| BytecodeError::Invalid)?)
            .ok_or(BytecodeError::Invalid)?;
        let end = pc
            .checked_add(usize::try_from(streams[1][index]).map_err(|_| BytecodeError::Invalid)?)
            .filter(|end| *end <= size)
            .ok_or(BytecodeError::Invalid)?;
        offset = offset
            .checked_add_signed(streams[2][index] as isize)
            .ok_or(BytecodeError::Invalid)?;
        let source_len = usize::try_from(streams[3][index]).map_err(|_| BytecodeError::Invalid)?;
        let source_end = offset
            .checked_add(source_len)
            .ok_or(BytecodeError::Invalid)?;
        if source.get(offset..source_end).is_none() {
            return Err(BytecodeError::Invalid);
        }
        let line_at = |byte| newlines.partition_point(|newline| *newline < byte) + 1;
        ranges.push(Range {
            start: pc,
            end,
            source: SourceRange {
                start_byte: offset,
                end_byte: source_end,
                start_line: line_at(offset),
                end_line: line_at(source_end.saturating_sub(1).max(offset)),
            },
        });
    }
    Ok(ranges)
}

fn stream(mut bytes: &[u8], signed: bool, count: usize) -> Result<Vec<i32>, BytecodeError> {
    let mut values = Vec::new();
    while let Some((&head, tail)) = bytes.split_first() {
        let value = if head == 255 {
            let (long, rest) = tail
                .split_first_chunk::<4>()
                .ok_or(BytecodeError::Invalid)?;
            bytes = rest;
            i32::from_be_bytes(*long)
        } else {
            bytes = tail;
            if signed {
                i32::from(i8::from_be_bytes([head]))
            } else {
                i32::from(head)
            }
        };
        values.push(value);
    }
    if values.len() != count {
        return Err(BytecodeError::Invalid);
    }
    Ok(values)
}

#[derive(Clone, Eq, PartialEq)]
struct Step {
    pc: usize,
    taken: Option<bool>,
}

#[derive(Clone)]
struct Path {
    pc: Option<usize>,
    steps: Vec<Step>,
}

enum Outcome {
    Exact(Vec<Step>),
    Ambiguous,
    Unmatched,
}

fn follow(map: &BTreeMap<usize, Instruction>, records: &[&str]) -> Outcome {
    if records.len() > MAX_RECORDS {
        return Outcome::Ambiguous;
    }
    let mut paths = vec![Path {
        pc: Some(0),
        steps: Vec::new(),
    }];
    for mnemonic in records {
        let mut next = Vec::new();
        for mut path in paths {
            let Some(pc) = path.pc else {
                continue;
            };
            let Some(inst) = map.get(&pc).filter(|inst| inst.mnemonic == *mnemonic) else {
                continue;
            };
            path.steps.push(Step { pc, taken: None });
            match inst.control {
                Control::Done => {
                    path.pc = None;
                    next.push(path);
                }
                Control::Jump(to) => {
                    path.pc = Some(to);
                    next.push(path);
                }
                Control::Branch(to) => branch(&mut next, path, to, inst.next),
                Control::Next => forward(&mut next, map, path, inst),
                Control::Unsupported => {}
            }
            if next.len() > MAX_STATES {
                return Outcome::Ambiguous;
            }
        }
        if next.is_empty() {
            return Outcome::Unmatched;
        }
        paths = next;
    }
    let mut done = paths.into_iter().filter(|path| path.pc.is_none());
    let Some(first) = done.next() else {
        return Outcome::Unmatched;
    };
    if done.any(|path| path.steps != first.steps) {
        Outcome::Ambiguous
    } else {
        Outcome::Exact(first.steps)
    }
}

fn branch(output: &mut Vec<Path>, mut path: Path, target: usize, fallthrough: usize) {
    path.steps.last_mut().unwrap().taken = Some(false);
    path.pc = Some(fallthrough);
    output.push(path.clone());
    path.steps.last_mut().unwrap().taken = Some(true);
    path.pc = Some(target);
    output.push(path);
}

fn forward(
    output: &mut Vec<Path>,
    map: &BTreeMap<usize, Instruction>,
    mut path: Path,
    inst: &Instruction,
) {
    path.pc = Some(inst.next);
    if let Some(successor) = map.get(&inst.next) {
        if let Control::Branch(target) = successor.control
            && matches!(
                inst.mnemonic.as_str(),
                "eq" | "neq" | "lt" | "gt" | "le" | "ge" | "streq" | "strneq"
            )
        {
            path.steps.push(Step {
                pc: inst.next,
                taken: None,
            });
            branch(output, path, target, successor.next);
            return;
        }
        if successor.mnemonic == "pop"
            && (inst.mnemonic.starts_with("store") || inst.mnemonic.starts_with("incr"))
        {
            path.steps.push(Step {
                pc: inst.next,
                taken: None,
            });
            path.pc = Some(successor.next);
        }
    }
    output.push(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_opcode_streams_with_distinct_paths_are_ambiguous() {
        let map = [
            (0, "jumpFalse1", 2, Control::Branch(5)),
            (2, "push1", 4, Control::Next),
            (4, "done", 5, Control::Done),
            (5, "push1", 7, Control::Next),
            (7, "done", 8, Control::Done),
        ]
        .into_iter()
        .map(|(pc, mnemonic, next, control)| {
            (
                pc,
                Instruction {
                    opcode: 0,
                    mnemonic: mnemonic.into(),
                    operand_hex: String::new(),
                    operands: Vec::new(),
                    literal_index: None,
                    next,
                    control,
                    source: None,
                },
            )
        })
        .collect();
        assert!(matches!(
            follow(&map, &["jumpFalse1", "push1", "done"]),
            Outcome::Ambiguous
        ));
        assert!(matches!(
            follow(&map, &["jumpFalse1", "push4", "done"]),
            Outcome::Unmatched
        ));
    }
}
