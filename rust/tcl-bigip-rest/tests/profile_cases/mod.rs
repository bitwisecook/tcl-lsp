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

use std::time::Duration;

use serde_json::Value;
use tcl_bigip_rest::{
    api::{Api, DeviceIdentity},
    profile::{Counter, RecordOrder, ReplayScope, TimingSample, replay},
};

use super::{Script, Step, answered};

const API_CAPTURE: &str = include_str!(
    "../../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/API-roles-20261208T130715Z.txt"
);
const REPLAY_CAPTURE: &str = include_str!(
    "../../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-20261208T103406Z.p1_sw.first.records.txt"
);
const RULE: &str = "/Common/__tcl_lsp_probe_fu21_api_rule";
const STATS: &str = "/mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule/stats";
const CONNECTIONS: &str = "/mgmt/tm/sys/connection?options=cs-server-port,19960,all-properties";

fn evidence(kind: &str, index: usize) -> Value {
    API_CAPTURE
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.starts_with('{')
                .then(|| serde_json::from_str::<Value>(line).ok())
                .flatten()
        })
        .filter(|row| row.get("kind").and_then(Value::as_str) == Some(kind))
        .nth(index)
        .unwrap()
}

#[test]
fn timing_preserves_zero_missing_and_large_counters_and_checks_baselines() {
    let before = evidence("tm:ltm:rule:rulestats", 0);
    let mut after = evidence("tm:ltm:rule:rulestats", 1);
    let fields = after["entries"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap()["nestedStats"]["entries"]
        .as_object_mut()
        .unwrap();
    fields.remove("aborts");
    fields.get_mut("totalExecutions").unwrap()["value"] =
        serde_json::json!(9_007_199_254_740_993_u64);
    let script = Script::new([
        Step::json("GET", STATS, &before),
        Step::json("GET", STATS, &after),
    ]);
    let api = Api::new(&script);
    let device = DeviceIdentity {
        member: "lab".into(),
        version: "21.1.0.1".into(),
        build: "0.0.26".into(),
    };
    let before = TimingSample {
        device: device.clone(),
        timing: api.rule_timing(RULE).unwrap(),
    };
    let mut after = TimingSample {
        device,
        timing: api.rule_timing(RULE).unwrap(),
    };
    assert_eq!(before.timing.events[0].aborts, Some(Counter(0)));
    assert_eq!(after.timing.events[0].aborts, None);
    assert_eq!(
        serde_json::to_value(&after).unwrap()["timing"]["events"][0]["executions"],
        "9007199254740993"
    );
    let interval = Duration::from_secs(5);
    assert_eq!(
        after.execution_deltas(&before, interval)[0].elapsed_nanoseconds,
        Counter(5_000_000_000)
    );
    assert_eq!(before.execution_deltas(&after, interval).len(), 0);
    after.timing.generation = Some(Counter(0));
    assert_eq!(after.execution_deltas(&before, interval).len(), 0);
    assert_eq!(script.0.borrow().len(), 0);
}

#[test]
fn stats_decode_connections_and_keep_role_denials_typed() {
    let body = evidence("tm:sys:connection:connectionstats", 0);
    let script = Script::new([
        Step::json("GET", CONNECTIONS, &body),
        answered(
            "GET",
            STATS,
            401,
            &serde_json::json!({"code":401,"message":"user doesn't have access to show ltm rule","apiError":1}),
        ),
    ]);
    let api = Api::new(&script);
    let snapshot = api.connections(19960).unwrap();
    assert_eq!(snapshot.connections[0].client_side.server_port, Some(19960));
    assert_eq!(snapshot.connections[0].server_side.server_port, Some(19990));
    assert_eq!(
        snapshot.connections[0].client_side.bytes_in,
        Some(Counter(2512))
    );
    assert_eq!(
        api.rule_timing(RULE).unwrap_err().class(),
        Some(tcl_bigip_rest::api::Class::Denied)
    );
}

#[test]
fn managed_connection_table_names_each_endpoint_and_preserves_leg_counters() {
    use tcl_bigip_rest::managed::{ConnectionDriver, ConnectionQuery};

    let body = evidence("tm:sys:connection:connectionstats", 0);
    let script = Script::new([Step::json("GET", CONNECTIONS, &body)]);
    let table = Api::new(&script)
        .connection_table(ConnectionQuery {
            listener_port: 19_960,
        })
        .unwrap();
    let [row] = table.connections.as_slice() else {
        panic!("expected one managed connection");
    };
    assert_eq!(row.client.address.to_string(), "192.168.9.80");
    assert_eq!(row.listener.port, Some(19_960));
    assert_eq!(row.appliance.as_ref().unwrap().port, Some(15_201));
    assert_eq!(row.origin.as_ref().unwrap().port, Some(19_990));
    assert_eq!(row.ip_protocol, Some(6));
    assert_eq!(row.client_leg.bytes_received, Some(Counter(2512)));
    assert_eq!(row.origin_leg.packets_received, Some(Counter(4)));
}

#[test]
fn managed_connection_preserves_ipv6_route_domain_and_missing_origin() {
    use tcl_bigip_rest::managed::{ConnectionDriver, ConnectionQuery};

    let mut body = evidence("tm:sys:connection:connectionstats", 0);
    let fields = body["entries"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap()["nestedStats"]["entries"]
        .as_object_mut()
        .unwrap();
    fields.insert(
        "csClientAddr".into(),
        serde_json::json!({"description":"2001:db8::1%0"}),
    );
    fields.retain(|name, _| !name.starts_with("ss"));
    let script = Script::new([Step::json("GET", CONNECTIONS, &body)]);
    let table = Api::new(&script)
        .connection_table(ConnectionQuery {
            listener_port: 19_960,
        })
        .unwrap();
    let row = &table.connections[0];
    assert_eq!(
        row.client.address.addr,
        "2001:db8::1".parse::<std::net::IpAddr>().unwrap()
    );
    assert_eq!(row.client.address.route_domain, Some(0));
    assert_eq!(row.origin, None);
    assert_eq!(row.appliance, None);
    assert_eq!(row.origin_leg.bytes_sent, None);
}

#[test]
fn replay_counts_completed_scoped_frames_in_either_delivery_order() {
    let scope = ReplayScope {
        virtual_path: "/Common/__tcl_lsp_probe_fu21_p3_vs",
        rule: "/Common/__tcl_lsp_probe_fu21_p3_p1_sw",
        event: "HTTP_REQUEST",
    };
    let result = replay(REPLAY_CAPTURE, &scope, RecordOrder::OldestFirst);
    assert_eq!(result.incomplete_events, 0);
    assert_eq!(result.command_stacks.len(), 1);
    assert_eq!(result.command_stacks[0].stack.last().unwrap(), "HTTP::path");
    assert_eq!(result.command_stacks[0].count, Counter(1));
    assert!(
        result
            .opcode_stacks
            .iter()
            .any(|row| row.stack.last().unwrap() == "push1" && row.count == Counter(3))
    );
    let instructions: Vec<_> = result
        .instructions
        .iter()
        .map(|step| (step.line, step.opcode.as_str()))
        .collect();
    assert_eq!(
        instructions,
        [
            (4, "push1"),
            (5, "push1"),
            (6, "invokeStk1"),
            (11, "push1"),
            (12, "starts_with"),
            (13, "storeScalarStk"),
            (15, "done"),
        ],
    );
    let two_events = format!("{}\n{REPLAY_CAPTURE}", REPLAY_CAPTURE.trim_end());
    let twice = replay(&two_events, &scope, RecordOrder::OldestFirst);
    assert_eq!(twice.instructions.len(), 14);
    let next = &twice.instructions[7];
    assert_eq!(next.line, REPLAY_CAPTURE.lines().count() + 4);
    assert_eq!(
        next.parent,
        result.frames.len() + result.instructions[0].parent
    );
    assert_eq!(twice.frames[next.parent].first_line, next.line - 1);
    let newest = REPLAY_CAPTURE.lines().rev().collect::<Vec<_>>().join("\n");
    let reverse = replay(&newest, &scope, RecordOrder::NewestFirst);
    assert_eq!(reverse.command_stacks[0].count, Counter(1));
    assert_eq!(reverse.instructions[0].opcode, "push1");
    assert_eq!(
        reverse.instructions[0].line,
        REPLAY_CAPTURE.lines().count() - 3
    );
    let incomplete = REPLAY_CAPTURE
        .lines()
        .take(7)
        .collect::<Vec<_>>()
        .join("\n");
    let result = replay(&incomplete, &scope, RecordOrder::OldestFirst);
    assert_eq!(result.incomplete_events, 1);
    assert_eq!(result.command_stacks.len(), 0);
    assert_eq!(result.opcode_stacks.len(), 0);
    assert_eq!(result.instructions.len(), 3);
}

#[test]
fn matched_bytecode_recovers_both_branch_arms_and_the_fused_loop_jump() {
    use tcl_bigip_rest::profile::attribute;

    let scope = ReplayScope {
        virtual_path: "/Common/__tcl_lsp_probe_fu21_s1_vs_b",
        rule: "/Common/__tcl_lsp_probe_fu21_s1_branch",
        event: "HTTP_REQUEST",
    };
    let capture = include_str!("branch-trace.txt");
    let bytecode = include_str!(
        "../../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.branch-rule.jsonl"
    );
    let trace = replay(capture, &scope, RecordOrder::OldestFirst);
    assert_eq!(trace.incomplete_events, 0);
    let attribution = serde_json::to_value(attribute(&trace, bytecode).unwrap()).unwrap();
    assert_eq!(attribution["exact"], 2);
    assert_eq!(attribution["ambiguous"], 0);
    let branches = attribution["branches"].as_array().unwrap();
    assert_eq!(branches[0]["pc"], 22);
    assert_eq!(branches[0]["taken"], "1");
    assert_eq!(branches[0]["fallthrough"], "1");
    assert_eq!(branches[1]["pc"], 67);
    assert_eq!(branches[1]["taken"], "6");
    assert_eq!(branches[1]["fallthrough"], "2");
    assert_eq!(attribution["lines"][0]["line"], 1);
    let instructions = attribution["instructions"].as_array().unwrap();
    assert_eq!(
        instructions.iter().find(|row| row["pc"] == 22).unwrap()["executions"],
        "2"
    );
    assert_eq!(
        instructions.iter().find(|row| row["pc"] == 67).unwrap()["executions"],
        "8"
    );
    let truncated: String = capture.lines().take(12).collect::<Vec<_>>().join("\n");
    let trace = replay(&truncated, &scope, RecordOrder::OldestFirst);
    let attribution = serde_json::to_value(attribute(&trace, bytecode).unwrap()).unwrap();
    assert_eq!(attribution["exact"], 0);
    assert_eq!(attribution["incomplete"], 1);
}

#[test]
fn disassembly_links_identical_opcodes_to_distinct_command_ranges() {
    use tcl_bigip_rest::profile::disassemble;

    let bytecode = include_str!(
        "../../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.branch-rule.jsonl"
    );
    let data = serde_json::to_value(disassemble(bytecode).unwrap()).unwrap();
    let listing = data["instructions"].as_array().unwrap();
    let instruction = |pc| listing.iter().find(|row| row["pc"] == pc).unwrap();
    let handler = data["handler_source"].as_str().unwrap();
    let left = instruction(24);
    let right = instruction(33);
    assert_eq!(left["mnemonic"], "push1");
    assert_eq!(left["operands"], right["operands"]);
    assert_eq!(left["literal_index"], 5);
    assert_eq!(left["source"]["start_byte"], 97);
    assert_eq!(right["source"]["start_byte"], 143);
    assert_eq!(&handler[97..121], &handler[143..167]);
    assert_eq!(left["source"]["end_byte"], 121);
    assert_eq!(right["source"]["end_byte"], 167);
    assert_eq!(instruction(22)["target_pc"], 33);
    assert_eq!(instruction(22)["fallthrough_pc"], 24);
    assert_eq!(instruction(22)["source"]["end_line"], 7);
    assert_eq!(instruction(67)["operands"][0]["value"], -18);
    assert_eq!(instruction(67)["target_pc"], 49);
    let control = &data["control_flow"];
    let blocks = control["blocks"].as_array().unwrap();
    assert_eq!(blocks[0], serde_json::json!({"start_pc":0, "end_pc":22}));
    let edges = control["edges"].as_array().unwrap();
    assert_eq!(edges[0]["from_pc"], 0);
    assert_eq!(edges[0]["to_pc"], 33);
    assert_eq!(edges[0]["kind"], "taken");
    assert_eq!(edges[1]["to_pc"], 24);
    assert_eq!(edges[1]["kind"], "fallthrough");
    assert_ne!(edges[0]["lane"], edges[1]["lane"]);
    assert!(
        edges
            .iter()
            .any(|edge| edge["from_pc"] == 61 && edge["to_pc"] == 49)
    );
    assert!(instruction(71)["source"].is_null());
    assert!(instruction(24)["executions"].is_null());
}

#[test]
fn unsupported_replay_opcode_keeps_its_disassembly_and_utf8_source_range() {
    use tcl_bigip_rest::profile::{attribute, disassemble};

    let bytecode = serde_json::json!({
        "code_hex": "0800",
        "source_hex": hex::encode("é😀"),
        "command_count": 1,
        "command_map_hex": "00010006",
        "command_map_offsets": [0, 1, 2, 3],
    })
    .to_string();
    let listing = serde_json::to_value(disassemble(&bytecode).unwrap()).unwrap();
    assert_eq!(listing["instructions"][0]["mnemonic"], "evalStk");
    assert_eq!(listing["instructions"][0]["source"]["end_byte"], 6);
    assert_eq!(listing["instructions"][1]["mnemonic"], "done");
    let scope = ReplayScope {
        virtual_path: "/Common/vs",
        rule: "/Common/r",
        event: "HTTP_REQUEST",
    };
    let trace = replay("", &scope, RecordOrder::OldestFirst);
    let result = serde_json::to_value(attribute(&trace, &bytecode).unwrap()).unwrap();
    assert_eq!(result["replay_unsupported"], serde_json::json!(["evalStk"]));
    assert_eq!(result["instructions"], listing["instructions"]);
}
