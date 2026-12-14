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

//! Read-only profiling observations and transformations.

mod attribution;
mod replay;

pub use attribution::{Attribution, BytecodeError, Disassembly, attribute, disassemble};

pub use replay::{
    Frame, Occurrence, OpcodeOccurrence, RecordOrder, Replay, ReplayScope, StackCount, replay,
};

#[cfg(not(target_family = "wasm"))]
use std::{collections::BTreeSet, time::Duration};

use serde::Serialize;
#[cfg(not(target_family = "wasm"))]
use serde_json::Value;

#[cfg(not(target_family = "wasm"))]
use crate::api::DeviceIdentity;

#[cfg(not(target_family = "wasm"))]
pub(crate) const RULE_STATS_KIND: &str = "tm:ltm:rule:rulestats";
#[cfg(not(target_family = "wasm"))]
pub(crate) const CONNECTION_STATS_KIND: &str = "tm:sys:connection:connectionstats";

/// Serialise counters as decimal strings for lossless JSON consumers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Counter(pub u64);

impl Serialize for Counter {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct EventTiming {
    pub event: String,
    pub priority: Option<Counter>,
    pub executions: Option<Counter>,
    pub failures: Option<Counter>,
    pub aborts: Option<Counter>,
    pub min_cycles: Option<Counter>,
    pub avg_cycles: Option<Counter>,
    pub max_cycles: Option<Counter>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RuleTiming {
    pub path: String,
    pub generation: Option<Counter>,
    pub events: Vec<EventTiming>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg(not(target_family = "wasm"))]
pub struct TimingSample {
    pub device: DeviceIdentity,
    pub timing: RuleTiming,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ExecutionDelta {
    pub event: String,
    pub priority: Option<Counter>,
    pub executions: Counter,
    pub elapsed_nanoseconds: Counter,
}

#[cfg(not(target_family = "wasm"))]
impl TimingSample {
    /// A lossless count and elapsed interval for executions per second.
    /// A different device, revision, or decreasing counter starts a new baseline.
    #[must_use]
    pub fn execution_deltas(&self, before: &Self, elapsed: Duration) -> Vec<ExecutionDelta> {
        let Ok(elapsed_ns) = u64::try_from(elapsed.as_nanos()) else {
            return Vec::new();
        };
        if elapsed_ns == 0
            || self.device != before.device
            || self.timing.path != before.timing.path
            || self.timing.generation.is_none()
            || self.timing.generation != before.timing.generation
        {
            return Vec::new();
        }
        self.timing
            .events
            .iter()
            .filter_map(|row| {
                let priority = row.priority?;
                let old = before
                    .timing
                    .events
                    .iter()
                    .find(|old| old.event == row.event && old.priority == Some(priority))?;
                let delta = row.executions?.0.checked_sub(old.executions?.0)?;
                Some(ExecutionDelta {
                    event: row.event.clone(),
                    priority: row.priority,
                    executions: Counter(delta),
                    elapsed_nanoseconds: Counter(elapsed_ns),
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ConnectionSnapshot {
    pub client_server_port: u16,
    pub connections: Vec<Connection>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Connection {
    pub client_side: ConnectionLeg,
    pub server_side: ConnectionLeg,
    pub protocol: Option<Counter>,
    pub idle_seconds: Option<Counter>,
    pub slot: Option<String>,
    pub tmm: Option<Counter>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ConnectionLeg {
    pub client_address: Option<String>,
    pub client_port: Option<u16>,
    pub server_address: Option<String>,
    pub server_port: Option<u16>,
    pub bytes_in: Option<Counter>,
    pub bytes_out: Option<Counter>,
    pub packets_in: Option<Counter>,
    pub packets_out: Option<Counter>,
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn decode_timing(
    body: &Value,
    rule: &str,
    warning: Option<String>,
) -> Option<RuleTiming> {
    let mut keys = BTreeSet::new();
    let mut events = Vec::new();
    for row in body.get("entries")?.as_object()?.values() {
        let stats = row.get("nestedStats")?;
        if stats.get("kind")?.as_str()? != RULE_STATS_KIND {
            return None;
        }
        let fields = stats.get("entries")?;
        if description(fields, "tmName")? != rule {
            return None;
        }
        let event = description(fields, "eventType")?;
        if event.is_empty() {
            return None;
        }
        let priority = counter(fields, "priority");
        if !keys.insert((event, priority.map(|value| value.0))) {
            return None;
        }
        events.push(EventTiming {
            event: event.into(),
            priority,
            executions: counter(fields, "totalExecutions"),
            failures: counter(fields, "failures"),
            aborts: counter(fields, "aborts"),
            min_cycles: counter(fields, "minCycles"),
            avg_cycles: counter(fields, "avgCycles"),
            max_cycles: counter(fields, "maxCycles"),
        });
    }
    events.sort_by(|first, second| {
        first.event.cmp(&second.event).then_with(|| {
            first
                .priority
                .map(|x| x.0)
                .cmp(&second.priority.map(|x| x.0))
        })
    });
    Some(RuleTiming {
        path: rule.into(),
        generation: body.get("generation").and_then(Value::as_u64).map(Counter),
        events,
        warning,
    })
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn decode_connections(
    body: &Value,
    port: u16,
    warning: Option<String>,
) -> Option<ConnectionSnapshot> {
    let mut connections = Vec::new();
    for row in body.get("entries")?.as_object()?.values() {
        let fields = row.pointer("/nestedStats/entries")?;
        fields.as_object()?;
        let client_side = leg(fields, "cs");
        if client_side.server_port != Some(port)
            || client_side.client_address.is_none()
            || client_side.server_address.is_none()
        {
            return None;
        }
        connections.push(Connection {
            client_side,
            server_side: leg(fields, "ss"),
            protocol: counter(fields, "protocol"),
            idle_seconds: counter(fields, "idleTime"),
            slot: description(fields, "slot").map(str::to_owned),
            tmm: counter(fields, "tmm"),
        });
    }
    Some(ConnectionSnapshot {
        client_server_port: port,
        connections,
        warning,
    })
}

#[cfg(not(target_family = "wasm"))]
fn leg(fields: &Value, prefix: &str) -> ConnectionLeg {
    let addr = |suffix| description(fields, &format!("{prefix}{suffix}")).map(str::to_owned);
    let read = |suffix| counter(fields, &format!("{prefix}{suffix}"));
    let port = |suffix| read(suffix).and_then(|value| u16::try_from(value.0).ok());
    ConnectionLeg {
        client_address: addr("ClientAddr"),
        client_port: port("ClientPort"),
        server_address: addr("ServerAddr"),
        server_port: port("ServerPort"),
        bytes_in: read("BytesIn"),
        bytes_out: read("BytesOut"),
        packets_in: read("PacketsIn"),
        packets_out: read("PacketsOut"),
    }
}

#[cfg(not(target_family = "wasm"))]
fn description<'a>(fields: &'a Value, key: &str) -> Option<&'a str> {
    fields.get(key)?.get("description")?.as_str()
}

#[cfg(not(target_family = "wasm"))]
fn counter(fields: &Value, key: &str) -> Option<Counter> {
    fields.get(key)?.get("value")?.as_u64().map(Counter)
}
