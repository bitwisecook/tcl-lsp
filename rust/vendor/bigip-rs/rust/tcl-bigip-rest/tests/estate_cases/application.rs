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

use super::*;
use tcl_bigip_rest::application::{
    GateDecision, Ingress, Progress, Release, Rollout, Stage, Strategy,
};

fn release(rollout: Strategy) -> Release {
    let mut topology = manifest();
    let mut ingress = BTreeMap::new();
    for site in &topology.sites {
        let listener = topology
            .objects
            .iter_mut()
            .find(|object| object.id == site.listener)
            .unwrap();
        let blue = listener.requires.first().unwrap().clone();
        let mut green = object(
            &blue.authority,
            Kind::Pool,
            &format!("/Common/{}-green", site.name),
            &[],
        );
        listener.desired = json!({"destination":"/Common/2026-west/[2001:db8::1%0].443"});
        green.desired = json!({"members":["/Common/Service/2001:db8::2%3.8443"]});
        listener.requires.insert(green.id.clone());
        ingress.insert(
            site.name.clone(),
            Ingress {
                listener: site.listener.clone(),
                blue,
                green: green.id.clone(),
            },
        );
        topology.objects.push(green);
    }
    for ingress in ingress.values() {
        let blue = topology
            .objects
            .iter_mut()
            .find(|object| object.id == ingress.blue)
            .unwrap();
        blue.desired = json!({"members":["/Common/Service/192.0.2.21"]});
    }
    Release {
        topology,
        blue_revision: "blue-v1".into(),
        green_revision: "green-v2".into(),
        ingress,
        rollout,
    }
}

fn initialise(stage: &Stage, backend: &mut Fixture) {
    let plan = serde_json::to_value(&stage.estate).unwrap();
    for step in stage.estate.steps() {
        let id = &step.object.id;
        let baseline = plan["baselines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|baseline| baseline["ingress"] == json!(id));
        let value = baseline.map_or_else(
            || step.object.desired.clone(),
            |baseline| baseline["value"].clone(),
        );
        backend.values.insert(
            id.clone(),
            Observation::Present {
                revision: "baseline".into(),
                owner: Some("checkout".into()),
                value,
                restorable: true,
            },
        );
    }
}

fn green(backend: &Fixture, ingress: &Ingress) -> u64 {
    let Observation::Present { value, .. } = &backend.values[&ingress.listener] else {
        panic!("listener is missing");
    };
    value["traffic_allocation"]
        .as_array()
        .unwrap()
        .iter()
        .find(|target| target["target"] == json!(ingress.green))
        .unwrap()["basis_points"]
        .as_u64()
        .unwrap()
}

#[test]
fn blue_green_promotes_and_rolls_back_without_writing_to_dependencies() {
    let release = release(Strategy::BlueGreen);
    let ingress = release.ingress.clone();
    let stages = release.plan().unwrap();
    let [stage] = stages.as_slice() else {
        panic!("expected one promotion");
    };
    assert!(stage.promotion);
    let mut backend = Fixture::default();
    initialise(stage, &mut backend);
    let mut journal = Journal::new(&stage.estate);
    let mut store = Store::default();
    Coordinator::new(&stage.estate, &mut backend, &mut store)
        .apply(&mut journal)
        .unwrap();
    assert_eq!(journal.mode(), Mode::Complete);
    assert_eq!(green(&backend, &ingress["east"]), 10_000);
    assert_eq!(green(&backend, &ingress["west"]), 10_000);
    assert_eq!(backend.writes.len(), 2);
    Coordinator::new(&stage.estate, &mut backend, &mut store)
        .apply(&mut journal)
        .unwrap();
    assert_eq!(backend.writes.len(), 2);

    backend.fail_drain = true;
    let pending = Coordinator::new(&stage.estate, &mut backend, &mut store)
        .rollback(&mut journal)
        .unwrap();
    assert_eq!(pending.len(), 2);
    assert_eq!(green(&backend, &ingress["east"]), 0);
    assert_eq!(green(&backend, &ingress["west"]), 0);
    backend.fail_drain = false;
    let pending = Coordinator::new(&stage.estate, &mut backend, &mut store)
        .rollback(&mut journal)
        .unwrap();
    assert_eq!(pending, []);
    assert_eq!(journal.mode(), Mode::RolledBack);
    assert_eq!(backend.writes.len(), 4);
    assert!(
        backend
            .writes
            .iter()
            .all(|(id, _)| id.kind == Kind::Virtual)
    );
}

#[test]
fn canary_promotion_failure_restores_the_last_allocation() {
    let release = release(Strategy::Canary {
        stages: vec![
            BTreeMap::from([("east".into(), 500)]),
            BTreeMap::from([("east".into(), 10_000), ("west".into(), 10_000)]),
        ],
    });
    let ingress = release.ingress.clone();
    let stages = release.plan().unwrap();
    let [canary, promotion] = stages.as_slice() else {
        panic!("expected canary and promotion");
    };
    assert!(!canary.promotion);
    assert!(promotion.promotion);
    assert_eq!(canary.allocations.len(), 1);
    let mut backend = Fixture::default();
    initialise(promotion, &mut backend);
    initialise(canary, &mut backend);
    let mut journal = Journal::new(&canary.estate);
    let mut store = Store::default();
    Coordinator::new(&canary.estate, &mut backend, &mut store)
        .apply(&mut journal)
        .unwrap();
    assert_eq!(green(&backend, &ingress["east"]), 500);
    assert_eq!(green(&backend, &ingress["west"]), 0);

    let mut journal = journal.roll_forward(&promotion.estate).unwrap();
    backend.fail = Some(ingress["west"].listener.clone());
    let result = Coordinator::new(&promotion.estate, &mut backend, &mut store).apply(&mut journal);
    assert!(matches!(result, Err(Error::ApplyFailed { pending, .. }) if pending.is_empty()));
    assert_eq!(journal.mode(), Mode::RolledBack);
    assert_eq!(green(&backend, &ingress["east"]), 500);
    assert_eq!(green(&backend, &ingress["west"]), 0);
    assert!(backend.writes.last().unwrap().1);
}

#[test]
fn stale_promotion_is_blocked_before_any_scope_changes() {
    let release = release(Strategy::Canary {
        stages: vec![
            BTreeMap::from([("east".into(), 500)]),
            BTreeMap::from([("east".into(), 10_000), ("west".into(), 10_000)]),
        ],
    });
    let stages = release.plan().unwrap();
    let mut backend = Fixture::default();
    initialise(&stages[1], &mut backend);
    initialise(&stages[0], &mut backend);
    let promotion = &stages[1].estate;
    let mut journal = Journal::new(promotion);
    let mut store = Store::default();
    assert!(
        Coordinator::new(promotion, &mut backend, &mut store)
            .apply(&mut journal)
            .is_err()
    );
    assert_eq!(backend.writes, []);
}

#[test]
fn rejects_incomplete_canary_and_non_distinct_deployments() {
    let incomplete = release(Strategy::Canary {
        stages: vec![
            BTreeMap::from([("east".into(), 500)]),
            BTreeMap::from([("east".into(), 10_000)]),
        ],
    });
    assert!(incomplete.plan().is_err());
    let mut repeated = release(Strategy::BlueGreen);
    let east = repeated.ingress.get_mut("east").unwrap();
    east.green = east.blue.clone();
    assert!(repeated.plan().is_err());
}

#[test]
fn equivalent_endpoint_spellings_use_typed_readback_and_bad_values_block() {
    let release = release(Strategy::BlueGreen);
    let ingress = release.ingress["east"].clone();
    let stage = release.plan().unwrap().pop().unwrap();
    let mut backend = Fixture::default();
    initialise(&stage, &mut backend);
    let Observation::Present { value, .. } = backend.values.get_mut(&ingress.listener).unwrap()
    else {
        panic!("expected a serving listener");
    };
    assert_eq!(
        value["destination"],
        "/Common/2026-west/[2001:db8::1%0]:443"
    );
    value["destination"] = "/Common/2026-west/2001:0db8::1%0.443".into();
    let Observation::Present { value, .. } = backend.values.get_mut(&ingress.green).unwrap() else {
        panic!("expected a prepared pool");
    };
    value["members"] = json!(["/Common/Service/2001:0db8::2%3.8443"]);
    let mut journal = Journal::new(&stage.estate);
    let mut store = Store::default();
    Coordinator::new(&stage.estate, &mut backend, &mut store)
        .apply(&mut journal)
        .unwrap();
    assert_eq!(green(&backend, &ingress), 10_000);
    assert_eq!(backend.writes.len(), 2);

    initialise(&stage, &mut backend);
    let Observation::Present { value, .. } = backend.values.get_mut(&ingress.listener).unwrap()
    else {
        panic!("expected a serving listener");
    };
    value["destination"] = "/Common/2026-west/[2001:db8::1]:443".into();
    let mut journal = Journal::new(&stage.estate);
    backend.writes.clear();
    assert!(
        Coordinator::new(&stage.estate, &mut backend, &mut store)
            .apply(&mut journal)
            .is_err()
    );
    assert_eq!(backend.writes, []);
}

#[test]
fn malformed_pool_member_prevents_rollout_planning() {
    let mut release = release(Strategy::BlueGreen);
    let green = &release.ingress["east"].green;
    let pool = release
        .topology
        .objects
        .iter_mut()
        .find(|object| &object.id == green)
        .unwrap();
    pool.desired = json!({"members":["2001:db8::2%3:8443"]});
    assert!(release.plan().unwrap_err().to_string().contains(".members"));
}

#[test]
fn resumed_canary_waits_for_approval_and_rejection_restores_blue() {
    let release = release(Strategy::Canary {
        stages: vec![
            BTreeMap::from([("east".into(), 500)]),
            BTreeMap::from([("east".into(), 10_000), ("west".into(), 10_000)]),
        ],
    });
    let ingress = release.ingress.clone();
    let mut rollout = Rollout::new(release.clone()).unwrap();
    let mut backend = Fixture::default();
    initialise(&rollout.stages()[1], &mut backend);
    initialise(&rollout.stages()[0], &mut backend);
    let mut store = Store {
        fail_at_complete: true,
        ..Store::default()
    };
    assert!(matches!(
        rollout.advance(&mut backend, &mut store, GateDecision::Approve),
        Err(Error::Storage(_))
    ));
    assert_eq!(rollout.mode(), Mode::Apply);
    assert_eq!(rollout.current_stage().number, 1);
    store.fail_at_complete = false;
    assert_eq!(
        rollout
            .advance(&mut backend, &mut store, GateDecision::Approve)
            .unwrap(),
        Progress::Verified
    );
    assert_eq!(backend.writes.len(), 1);
    let journal = serde_json::from_slice(store.saved.as_deref().unwrap()).unwrap();
    let mut rollout = Rollout::new(release).unwrap().resume(journal).unwrap();
    assert_eq!(rollout.current_stage().number, 1);
    assert_eq!(
        rollout
            .advance(&mut backend, &mut store, GateDecision::Hold)
            .unwrap(),
        Progress::Held
    );
    assert_eq!(green(&backend, &ingress["east"]), 500);
    assert_eq!(backend.writes.len(), 1);
    assert_eq!(
        rollout
            .advance(&mut backend, &mut store, GateDecision::Reject)
            .unwrap(),
        Progress::RolledBack
    );
    assert_eq!(green(&backend, &ingress["east"]), 0);
    assert_eq!(green(&backend, &ingress["west"]), 0);
    assert_eq!(backend.writes.len(), 2);
}
