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

//! Exercise the native BIG-IP layers with in-memory exchanges and saved captures.

use std::{collections::BTreeMap, env, error::Error, fs, path::Path};

use serde::Deserialize;
use serde_json::{Value, json};
use tcl_bigip_io::PassphraseOptions;
use tcl_bigip_rest::{
    api::Api,
    appliance::Appliance,
    application::{GateDecision, Release, Rollout},
    archive::{ArchiveDriver, Format},
    bindings::invoke_bytes,
    estate::{Authority, Backend, Journal, JournalStore, Manifest, Mode, Plan, PlanStep},
    http::{Method, Request, Response},
    lifecycle::{Change, CheckedChange, Kind, ObjectId, Observation, WriteResult},
    managed::{
        ConnectionDriver, ConnectionQuery, MonitorPolicy, ReadDriver, ReadError, TmshDriver,
        TmshList, TmshTransport,
    },
    profile::{RecordOrder, ReplayScope, disassemble, replay},
    transport::{self, Transport},
};

const ESTATE: &str = include_str!("../../../docs/design/f5/examples/checkout-estate.json");
const RELEASE: &str =
    include_str!("../../../docs/design/f5/examples/checkout-two-site-release.json");
const TRACE: &str = include_str!("../tests/profile_cases/branch-trace.txt");
const BYTECODE: &str = include_str!(
    "../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/opcode-probe.jsonl"
);
const STATS_CAPTURE: &str = include_str!(
    "../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/API-roles-20261208T130715Z.txt"
);
const CONNECTION_STATS: &str = "/mgmt/tm/sys/connection";
const RULE_STATS: &str = "/mgmt/tm/ltm/rule/~Common~__tcl_lsp_probe_fu21_api_rule/stats";
const VIRTUAL: &str = "/Common/checkout";

struct RecordedRest;

impl Transport for RecordedRest {
    fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, transport::Error> {
        assert_eq!(request.method(), Method::GET);
        let body = match request.uri().path() {
            "/mgmt/tm/ltm/virtual/~Common~checkout" => {
                json!({"kind": "tm:ltm:virtual:virtualstate", "fullPath": VIRTUAL,
                       "generation": 7, "rules": ["/Common/example"]})
            }
            "/mgmt/tm/sys/version" => json!({"entries": {"version": {"nestedStats": {"entries": {
                "Version": {"description": "21.1.0.1"}, "Build": {"description": "0.0.26"}
            }}}}}),
            "/mgmt/tm/cm/device" => json!({"items": [{"selfDevice": true, "machineId": "east-a"}]}),
            CONNECTION_STATS => {
                assert_eq!(
                    request.uri().query(),
                    Some("options=cs-server-port,19960,all-properties")
                );
                recorded_stats("tm:sys:connection:connectionstats")
            }
            RULE_STATS => recorded_stats("tm:ltm:rule:rulestats"),
            path => unreachable!("no recorded response for {path}"),
        };
        Ok(Response::new(body.to_string().into_bytes()))
    }
}

fn recorded_stats(kind: &str) -> Value {
    STATS_CAPTURE
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|row| row["kind"] == kind)
        .unwrap_or_else(|| panic!("no captured {kind}"))
}

struct RecordedTmsh;

impl TmshTransport for RecordedTmsh {
    fn list(&self, request: &TmshList<'_>) -> Result<String, ReadError> {
        assert_eq!(
            request.shell_command(),
            "tmsh list ltm virtual /Common/checkout"
        );
        Ok("ltm virtual /Common/checkout {\n rules { /Common/example }\n}\n".into())
    }
}

fn read_appliance_layers() -> Result<(), Box<dyn Error>> {
    let request = Request::get("/mgmt/tm/ltm/virtual/~Common~checkout").body(Vec::new())?;
    let exchange = RecordedRest.send(request)?;
    assert_eq!(exchange.status(), 200);

    let api = Api::new(RecordedRest);
    let appliance = Appliance::connect(api)?;
    let attachments = appliance.attachments(VIRTUAL)?;
    assert_eq!(attachments.value(), &["/Common/example"]);
    assert_eq!(attachments.generation(), Some(7));

    let connections = appliance.api().connection_table(ConnectionQuery {
        listener_port: 19960,
    })?;
    for row in connections.connections {
        println!(
            "client {:?}, listener {:?}, origin {:?}",
            row.client, row.listener, row.origin
        );
    }
    let timing = appliance.profile_timing("/Common/__tcl_lsp_probe_fu21_api_rule")?;
    for event in timing.timing.events {
        println!("{} timing executions: {:?}", event.event, event.executions);
    }

    let object = ObjectId {
        authority: "east".into(),
        partition: "Common".into(),
        kind: Kind::Virtual,
        name: VIRTUAL.into(),
    };
    let tmsh = TmshDriver::new("east-a".into(), RecordedTmsh);
    let projection = json!({"rule_paths": null});
    let read = tmsh.observe("east-a", &object, &projection)?;
    let archive = ArchiveDriver::open(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bindings/bigip/examples/checkout.scf"),
        Format::Scf,
        &PassphraseOptions::default(),
    )?;
    let historical = ReadDriver::observe(&archive, "east-a", &object, &projection)?;
    for observation in [read, historical] {
        assert!(matches!(observation, Observation::Present { value, .. }
            if value["rule_paths"] == json!(["/Common/example"])));
    }

    let desired = json!({"rule_paths": ["/Common/another"]});
    let baseline = Observation::Present {
        revision: "fixture-revision-7".into(),
        owner: Some("checkout".into()),
        value: json!({"rule_paths": ["/Common/example"]}),
        restorable: true,
    };
    let change = CheckedChange {
        object: &object,
        expected: &baseline,
        owner: "checkout",
        change: Change::Ensure(&desired),
    };
    assert!(change.operations().is_some());
    println!("checked fence: {}", change.cooperative_fence()?.name());
    let monitor = MonitorPolicy::parse("min 1 of { /Common/tcp /Common/https }")?;
    assert_eq!(monitor.projection()["minimum"], 1);
    Ok(())
}

#[derive(Deserialize)]
struct EstateRequest {
    manifest: Manifest,
    observed: Vec<Observed>,
}

#[derive(Deserialize)]
struct Observed {
    id: ObjectId,
    observation: Observation,
}

fn preview_estate() -> Result<(), Box<dyn Error>> {
    let input: EstateRequest = serde_json::from_str(ESTATE)?;
    let observations = input
        .observed
        .into_iter()
        .map(|row| (row.id, row.observation))
        .collect();
    let plan = Plan::build(input.manifest)?;
    for step in plan.preview(&observations) {
        println!("{:?} {}", step.action, step.id.name);
    }
    Ok(())
}

struct FixtureWorker {
    objects: BTreeMap<ObjectId, Observation>,
    reject: ObjectId,
    revision: u64,
}

impl Backend for FixtureWorker {
    fn observe(&mut self, _: &Authority, id: &ObjectId) -> Result<Observation, String> {
        self.objects
            .get(id)
            .cloned()
            .ok_or_else(|| format!("missing {}", id.name))
    }

    fn qualify(&mut self, _: &Authority, change: CheckedChange<'_>) -> Result<(), String> {
        change
            .operations()
            .ok_or_else(|| "inverse unavailable".into())
            .map(|_| ())
    }

    fn write(&mut self, _: &Authority, change: CheckedChange<'_>) -> WriteResult {
        if self.objects.get(change.object) != Some(change.expected) {
            return WriteResult::Refused("fixture baseline changed".into());
        }
        self.revision += 1;
        let next = match change.change {
            Change::Ensure(_) if change.object == &self.reject => {
                return WriteResult::Refused("fixture west refused promotion".into());
            }
            Change::Ensure(value) => Observation::Present {
                revision: self.revision.to_string(),
                owner: Some(change.owner.into()),
                value: value.clone(),
                restorable: true,
            },
            Change::Restore(previous) => previous.clone(),
            Change::Delete => Observation::Absent,
        };
        self.objects.insert(change.object.clone(), next);
        WriteResult::Applied
    }

    fn verify(&mut self, _: &Authority, step: &PlanStep) -> Result<(), String> {
        match self.objects.get(&step.object.id) {
            Some(Observation::Present { value, .. }) if *value == step.object.desired => Ok(()),
            _ => Err("fixture verification failed".into()),
        }
    }

    fn verify_restored(
        &mut self,
        _: &Authority,
        step: &PlanStep,
        expected: &Observation,
    ) -> Result<(), String> {
        if self.objects.get(&step.object.id) == Some(expected) {
            Ok(())
        } else {
            Err("fixture restore verification failed".into())
        }
    }

    fn drained(&mut self, _: &Authority, _: &PlanStep) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
struct FixtureJournal(Option<Value>);

impl JournalStore for FixtureJournal {
    fn checkpoint(&mut self, journal: &Journal) -> Result<(), String> {
        self.0 = Some(serde_json::to_value(journal).map_err(|error| error.to_string())?);
        Ok(())
    }
}

fn rehearse_release() -> Result<(), Box<dyn Error>> {
    let release: Release = serde_json::from_str(RELEASE)?;
    let east = release.ingress["east"].listener.clone();
    let west = release.ingress["west"].listener.clone();
    let mut rollout = Rollout::new(release)?;
    let mut objects = BTreeMap::new();
    for stage in rollout.stages().iter().rev() {
        for step in stage.estate.steps() {
            let id = &step.object.id;
            objects.insert(
                id.clone(),
                Observation::Present {
                    revision: "fixture-baseline".into(),
                    owner: Some("checkout".into()),
                    value: stage
                        .estate
                        .allocation_before(id)
                        .unwrap_or(&step.object.desired)
                        .clone(),
                    restorable: true,
                },
            );
        }
    }
    let mut worker = FixtureWorker {
        objects,
        reject: west,
        revision: 0,
    };
    let mut store = FixtureJournal::default();
    rollout.advance(&mut worker, &mut store, GateDecision::Approve)?;
    let canary = worker.objects[&east].clone();
    let failure = rollout.advance(&mut worker, &mut store, GateDecision::Approve);
    assert!(
        matches!(failure, Err(tcl_bigip_rest::estate::Error::ApplyFailed { pending, .. }) if pending.is_empty())
    );
    assert_eq!(rollout.mode(), Mode::RolledBack);
    assert_eq!(worker.objects[&east], canary);
    println!("west refused promotion; east canary restored");
    Ok(())
}

fn replay_profile() -> Result<(), Box<dyn Error>> {
    let scope = ReplayScope {
        virtual_path: "/Common/__tcl_lsp_probe_fu21_s1_vs_b",
        rule: "/Common/__tcl_lsp_probe_fu21_s1_branch",
        event: "HTTP_REQUEST",
    };
    let capture = replay(TRACE, &scope, RecordOrder::OldestFirst);
    assert!(!capture.opcode_stacks.is_empty());
    let listing = disassemble(BYTECODE.lines().next().ok_or("missing bytecode fixture")?)?;
    println!(
        "{} opcode stacks, build {}",
        capture.opcode_stacks.len(),
        listing.build
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut paths = env::args_os().skip(1).peekable();
    if paths.peek().is_some() {
        for path in paths {
            println!("{}", invoke_bytes(&fs::read(path)?)?);
        }
        return Ok(());
    }
    read_appliance_layers()?;
    preview_estate()?;
    rehearse_release()?;
    replay_profile()
}
