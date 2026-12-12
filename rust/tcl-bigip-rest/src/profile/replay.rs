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

use std::collections::BTreeMap;

use serde::Serialize;

use super::Counter;

#[derive(Clone, Copy, Debug)]
pub enum RecordOrder {
    OldestFirst,
    NewestFirst,
}

#[derive(Serialize)]
pub struct ReplayScope<'a> {
    pub virtual_path: &'a str,
    pub rule: &'a str,
    pub event: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    Event,
    Rule,
    RuleVm,
    Command,
    CommandVm,
}

#[derive(Clone, Debug, Serialize)]
pub struct Occurrence {
    pub frame: Frame,
    pub subject: String,
    pub parent: Option<usize>,
    pub first_line: usize,
    pub last_line: Option<usize>,
    pub first_raw_time: Counter,
    pub last_raw_time: Option<Counter>,
    pub flow: String,
    pub tmm: String,
}

#[derive(Debug, Serialize)]
pub struct OpcodeOccurrence {
    pub opcode: String,
    pub parent: usize,
    pub line: usize,
}

#[derive(Debug, Serialize)]
pub struct StackCount {
    pub stack: Vec<String>,
    pub count: Counter,
}

#[derive(Debug, Serialize)]
pub struct Replay {
    pub frames: Vec<Occurrence>,
    #[serde(skip)]
    pub(crate) complete_events: Vec<usize>,
    pub instructions: Vec<OpcodeOccurrence>,
    pub command_stacks: Vec<StackCount>,
    pub opcode_stacks: Vec<StackCount>,
    pub malformed_lines: Vec<usize>,
    pub incomplete_events: usize,
    pub unattributed_records: usize,
    pub capture_notices: Vec<usize>,
}

type Counts = BTreeMap<Vec<String>, u64>;

#[derive(Default)]
struct Event {
    frames: Vec<Occurrence>,
    open: Vec<usize>,
    instructions: Vec<OpcodeOccurrence>,
    commands: Counts,
    opcodes: Counts,
    last_time: u64,
    invalid: bool,
    foreign_depth: usize,
}

enum Kind {
    Entry(Frame),
    Exit(Frame),
    Opcode,
    Other,
}

struct Record<'a> {
    kind: Kind,
    raw_time: u64,
    number: usize,
    virtual_path: &'a str,
    subject: &'a str,
    tmm: &'a str,
    flow: &'a str,
    tuple: &'a str,
}

impl<'a> Record<'a> {
    fn parse(payload: &'a str, number: usize) -> Option<Self> {
        let mut fields = payload.splitn(7, ',');
        let raw_time = fields.next()?.parse().ok()?;
        let kind = match fields.next()? {
            "RP_EVENT_ENTRY" => Kind::Entry(Frame::Event),
            "RP_EVENT_EXIT" => Kind::Exit(Frame::Event),
            "RP_RULE_ENTRY" => Kind::Entry(Frame::Rule),
            "RP_RULE_EXIT" => Kind::Exit(Frame::Rule),
            "RP_RULE_VM_ENTRY" => Kind::Entry(Frame::RuleVm),
            "RP_RULE_VM_EXIT" => Kind::Exit(Frame::RuleVm),
            "RP_CMD_VM_ENTRY" => Kind::Entry(Frame::CommandVm),
            "RP_CMD_VM_EXIT" => Kind::Exit(Frame::CommandVm),
            "RP_CMD_ENTRY" => Kind::Entry(Frame::Command),
            "RP_CMD_EXIT" => Kind::Exit(Frame::Command),
            "RP_CMD_BYTECODE" => Kind::Opcode,
            "RP_VAR_MOD" => Kind::Other,
            _ => return None,
        };
        let virtual_path = fields.next()?;
        let subject = fields.next()?;
        let tmm = fields.next()?;
        let flow = fields.next()?;
        let tuple = fields.next()?;
        // number-drift-ok: a hexadecimal profiler flow identifier.
        let flow_id = flow.strip_prefix("0x");
        if !virtual_path.starts_with('/')
            || subject.is_empty()
            || tmm.parse::<u32>().is_err()
            || !flow_id
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
            || tuple.split(',').count() < 6
        {
            return None;
        }
        Some(Self {
            kind,
            raw_time,
            number,
            virtual_path,
            subject,
            tmm,
            flow,
            tuple,
        })
    }
}

/// Normalise one captured log snapshot. Times are opaque ordering evidence.
/// Folded counts come only from complete, unambiguous groups in the requested scope.
#[must_use]
pub fn replay(log: &str, scope: &ReplayScope<'_>, order: RecordOrder) -> Replay {
    let mut output = Replay {
        frames: Vec::new(),
        complete_events: Vec::new(),
        instructions: Vec::new(),
        command_stacks: Vec::new(),
        opcode_stacks: Vec::new(),
        malformed_lines: Vec::new(),
        incomplete_events: 0,
        unattributed_records: 0,
        capture_notices: Vec::new(),
    };
    let mut active = BTreeMap::new();
    let mut commands = Counts::new();
    let mut opcodes = Counts::new();
    let lines: Vec<_> = log.lines().enumerate().collect();
    let mut lines = lines.into_iter();
    while let Some((line, text)) = match order {
        RecordOrder::OldestFirst => lines.next(),
        RecordOrder::NewestFirst => lines.next_back(),
    } {
        if let Some(record) = parse_line(text, line + 1, &mut output) {
            if record.virtual_path != scope.virtual_path {
                continue;
            }
            let key = (record.tmm, record.flow, record.tuple);
            match record.kind {
                Kind::Entry(Frame::Event) => {
                    if let Some(event) = active.remove(&key) {
                        finish(event, false, &mut output, &mut commands, &mut opcodes);
                    }
                    if record.subject == scope.event {
                        let mut event = Event {
                            last_time: record.raw_time,
                            ..Event::default()
                        };
                        event.open_frame(Frame::Event, &record);
                        active.insert(key, event);
                    }
                }
                Kind::Exit(Frame::Event) => {
                    if let Some(mut event) = active.remove(&key) {
                        event.process(&record, scope.rule, &mut output.unattributed_records);
                        finish(
                            event,
                            record.subject == scope.event,
                            &mut output,
                            &mut commands,
                            &mut opcodes,
                        );
                    } else if record.subject == scope.event {
                        output.incomplete_events += 1;
                    }
                }
                _ => {
                    if let Some(event) = active.get_mut(&key) {
                        event.process(&record, scope.rule, &mut output.unattributed_records);
                    }
                }
            }
        }
    }
    for event in active.into_values() {
        finish(event, false, &mut output, &mut commands, &mut opcodes);
    }
    output.command_stacks = as_stacks(commands);
    output.opcode_stacks = as_stacks(opcodes);
    output
}

fn parse_line<'a>(line: &'a str, number: usize, output: &mut Replay) -> Option<Record<'a>> {
    let payload = line.trim();
    let payload = if payload.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && !payload.contains(" tmm[")
    {
        payload
    } else {
        payload
            .split_once(" tmm[")
            .and_then(|(_, tail)| tail.split_once("]: "))
            .map_or(payload, |(_, payload)| payload)
    };
    if payload.contains(",RP_") {
        let record = Record::parse(payload, number);
        if record.is_none() {
            output.malformed_lines.push(number);
        }
        record
    } else {
        if payload.contains("record limit") || payload.contains("max records") {
            output.capture_notices.push(number);
        }
        None
    }
}

impl Event {
    fn open_frame(&mut self, frame: Frame, record: &Record<'_>) {
        if self.open.len() >= 256 {
            self.invalid = true;
            return;
        }
        let index = self.frames.len();
        self.frames.push(Occurrence {
            frame,
            subject: record.subject.into(),
            parent: self.open.last().copied(),
            first_line: record.number,
            last_line: None,
            first_raw_time: Counter(record.raw_time),
            last_raw_time: None,
            flow: record.flow.into(),
            tmm: record.tmm.into(),
        });
        self.open.push(index);
    }

    fn process(&mut self, record: &Record<'_>, rule: &str, unattributed: &mut usize) {
        self.invalid |= self.last_time > record.raw_time;
        self.last_time = record.raw_time;
        if self.invalid {
            return;
        }
        let has_rule = self.open.iter().any(|&index| {
            let frame = &self.frames[index];
            matches!(frame.frame, Frame::Rule | Frame::RuleVm) && frame.subject == rule
        });
        if matches!(record.kind, Kind::Entry(Frame::Rule | Frame::RuleVm))
            && (self.foreign_depth != 0 || record.subject != rule)
        {
            self.invalid |= has_rule;
            self.foreign_depth += 1;
            *unattributed += 1;
            return;
        }
        if self.foreign_depth != 0 && !matches!(record.kind, Kind::Exit(Frame::Event)) {
            if matches!(record.kind, Kind::Exit(Frame::Rule | Frame::RuleVm)) {
                self.foreign_depth -= 1;
            }
            *unattributed += 1;
            return;
        }
        let belongs = match record.kind {
            Kind::Entry(Frame::Rule | Frame::RuleVm) | Kind::Exit(Frame::Rule | Frame::RuleVm) => {
                record.subject == rule
            }
            Kind::Exit(Frame::Event) => true,
            _ => has_rule,
        };
        if !belongs {
            *unattributed += 1;
            return;
        }
        match record.kind {
            Kind::Entry(frame) => {
                self.open_frame(frame, record);
                if frame == Frame::CommandVm {
                    let path = self.stack();
                    *self.commands.entry(path).or_default() += 1;
                }
            }
            Kind::Exit(expected) => {
                if let Some(frame) = self.open.last().map(|&index| &mut self.frames[index])
                    && frame.frame == expected
                    && frame.subject == record.subject
                {
                    frame.last_line = Some(record.number);
                    frame.last_raw_time = Some(Counter(record.raw_time));
                    self.open.pop();
                } else {
                    self.invalid = true;
                }
            }
            Kind::Opcode => {
                if let Some(&parent) = self.open.last() {
                    self.instructions.push(OpcodeOccurrence {
                        opcode: record.subject.into(),
                        parent,
                        line: record.number,
                    });
                }
                let mut path = self.stack();
                path.push(record.subject.into());
                *self.opcodes.entry(path).or_default() += 1;
            }
            Kind::Other => {}
        }
    }

    fn stack(&self) -> Vec<String> {
        self.open
            .iter()
            .map(|&index| &self.frames[index])
            .filter(|frame| matches!(frame.frame, Frame::Event | Frame::Rule | Frame::CommandVm))
            .map(|frame| frame.subject.clone())
            .collect()
    }
}

fn finish(
    event: Event,
    closed: bool,
    result: &mut Replay,
    commands: &mut Counts,
    opcodes: &mut Counts,
) {
    if !closed || event.invalid || !event.open.is_empty() || event.foreign_depth != 0 {
        result.incomplete_events += 1;
    } else {
        result.complete_events.push(result.frames.len());
        for (stack, count) in event.commands {
            *commands.entry(stack).or_default() += count;
        }
        for (stack, count) in event.opcodes {
            *opcodes.entry(stack).or_default() += count;
        }
    }
    let base = result.frames.len();
    result
        .instructions
        .extend(event.instructions.into_iter().map(|mut instruction| {
            instruction.parent += base;
            instruction
        }));
    result
        .frames
        .extend(event.frames.into_iter().map(|mut frame| {
            frame.parent = frame.parent.map(|index| base + index);
            frame
        }));
}

fn as_stacks(counts: Counts) -> Vec<StackCount> {
    counts
        .into_iter()
        .map(|(stack, count)| StackCount {
            stack,
            count: Counter(count),
        })
        .collect()
}
