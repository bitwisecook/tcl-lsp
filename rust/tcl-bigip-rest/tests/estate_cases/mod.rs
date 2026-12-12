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

mod application;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use tcl_bigip::value::ObjectMutation::{Create, Delete, Update};
use tcl_bigip_rest::estate::{
    Authority, AuthorityKind, Backend, Coordinator, Error, Journal, JournalStore, Manifest, Mode,
    Object, Plan, PlanStep, Retirement, RetirementInventory, RetirementObject, Site, StepState,
    SweepResult, VirtualTransaction,
};
use tcl_bigip_rest::lifecycle::{Change, CheckedChange, Kind, ObjectId, Observation, WriteResult};

#[test]
fn checked_object_edits_pair_forward_and_inverse_operations() {
    let object = object("east", Kind::Virtual, "/Common/vs", &[]);
    let owner = "checkout";
    let before = json!({"pool": "/Common/blue"});
    let after = json!({"pool": "/Common/green"});
    let present = Observation::Present {
        revision: "1".into(),
        owner: Some(owner.into()),
        value: before.clone(),
        restorable: true,
    };
    let absent = absent("0");
    for (expected, change, forward, inverse) in [
        (&absent, Change::Ensure(&after), Create(&after), Delete),
        (
            &present,
            Change::Ensure(&after),
            Update(&after),
            Update(&before),
        ),
        (&present, Change::Delete, Delete, Create(&before)),
    ] {
        let checked = CheckedChange {
            object: &object.id,
            expected,
            owner,
            change,
        };
        let operations = checked.operations().unwrap();
        assert_eq!((operations.forward, operations.inverse), (forward, inverse));
    }
}

fn object(authority: &str, kind: Kind, name: &str, requires: &[ObjectId]) -> Object {
    Object {
        id: ObjectId {
            authority: authority.into(),
            partition: "Common".into(),
            kind,
            name: name.into(),
        },
        desired: json!({"value": name}),
        requires: requires.iter().cloned().collect(),
        borrowed: false,
    }
}

fn manifest() -> Manifest {
    let authorities = [
        ("east", AuthorityKind::Ltm),
        ("west", AuthorityKind::Ltm),
        ("dns", AuthorityKind::Dns),
    ]
    .into_iter()
    .map(|(name, kind)| {
        let writer = format!("{name}-writer");
        (
            name.into(),
            Authority {
                kind,
                members: BTreeSet::from([writer.clone()]),
                writer,
            },
        )
    })
    .collect();
    let mut objects = Vec::new();
    let mut sites = Vec::new();
    for name in ["west", "east"] {
        let pool = object(name, Kind::Pool, &format!("/Common/{name}-pool"), &[]);
        let listener = object(
            name,
            Kind::Virtual,
            &format!("/Common/{name}-listener"),
            std::slice::from_ref(&pool.id),
        );
        let member = object(
            "dns",
            Kind::DnsServerVirtual,
            &format!("/Common/{name}-member"),
            std::slice::from_ref(&listener.id),
        );
        sites.push(Site {
            name: name.into(),
            listener: listener.id.clone(),
            dns_member: member.id.clone(),
        });
        objects.extend([member, listener, pool]);
    }
    let pool = object(
        "dns",
        Kind::DnsPool,
        "/Common/checkout-pool",
        &sites
            .iter()
            .map(|site| site.dns_member.clone())
            .collect::<Vec<_>>(),
    );
    let mut wide = object(
        "dns",
        Kind::WideIp,
        "/Common/checkout.example.net",
        std::slice::from_ref(&pool.id),
    );
    wide.desired = json!({"record_type":"A"});
    let publication = wide.id.clone();
    objects.extend([wide, pool]);
    Manifest {
        application: "checkout".into(),
        revision: "r1".into(),
        authorities,
        sites,
        publication,
        objects,
    }
}

fn absent(revision: impl Into<String>) -> Observation {
    Observation::VersionedAbsent {
        revision: revision.into(),
    }
}

#[derive(Default)]
struct Fixture {
    values: BTreeMap<ObjectId, Observation>,
    writes: Vec<(ObjectId, bool)>,
    fail: Option<ObjectId>,
    denied: Option<ObjectId>,
    fail_after_apply: bool,
    unavailable: Option<ObjectId>,
    fail_drain: bool,
    fail_at_barrier: Option<ObjectId>,
    verified: BTreeSet<ObjectId>,
    committed_fences: BTreeSet<String>,
}

impl Backend for Fixture {
    fn observe(&mut self, _: &Authority, object: &ObjectId) -> Result<Observation, String> {
        if self.unavailable.as_ref() == Some(object) {
            return Err("writer disconnected".into());
        }
        Ok(self
            .values
            .get(object)
            .cloned()
            .unwrap_or_else(|| absent("0")))
    }

    fn qualify(&mut self, _: &Authority, change: CheckedChange<'_>) -> Result<(), String> {
        if self.denied.as_ref() == Some(change.object) {
            return Err("principal cannot perform the forward operation or its inverse".into());
        }
        Ok(())
    }

    fn write(&mut self, authority: &Authority, change: CheckedChange<'_>) -> WriteResult {
        let fence = change.cooperative_fence().unwrap();
        if self.committed_fences.contains(fence.name()) {
            return WriteResult::Refused("duplicate fence".into());
        }
        assert_eq!(
            &self.observe(authority, change.object).unwrap(),
            change.expected
        );
        let mut result = WriteResult::Applied;
        let next = match change.change {
            Change::Ensure(value) => {
                self.writes.push((change.object.clone(), false));
                if self.fail.as_ref() == Some(change.object) {
                    if !self.fail_after_apply {
                        return WriteResult::Refused("write refused".into());
                    }
                    self.unavailable = Some(change.object.clone());
                    result = WriteResult::Uncertain("response lost".into());
                }
                Observation::Present {
                    revision: self.writes.len().to_string(),
                    owner: Some(change.owner.into()),
                    value: value.clone(),
                    restorable: true,
                }
            }
            Change::Restore(before) => {
                self.writes.push((change.object.clone(), true));
                match before {
                    Observation::Present {
                        owner,
                        value,
                        restorable,
                        ..
                    } => Observation::Present {
                        revision: self.writes.len().to_string(),
                        owner: owner.clone(),
                        value: value.clone(),
                        restorable: *restorable,
                    },
                    _ => absent(self.writes.len().to_string()),
                }
            }
            Change::Delete => {
                self.writes.push((change.object.clone(), true));
                absent(self.writes.len().to_string())
            }
        };
        self.committed_fences.insert(fence.name().into());
        self.values.insert(change.object.clone(), next);
        result
    }

    fn verify(&mut self, _: &Authority, step: &PlanStep) -> Result<(), String> {
        let first = self.verified.insert(step.object.id.clone());
        if !first && self.fail_at_barrier.as_ref() == Some(&step.object.id) {
            Err("site lost health before publication".into())
        } else {
            Ok(())
        }
    }

    fn verify_restored(
        &mut self,
        _: &Authority,
        _: &PlanStep,
        _: &Observation,
    ) -> Result<(), String> {
        Ok(())
    }

    fn drained(&mut self, _: &Authority, _: &PlanStep) -> Result<(), String> {
        if self.fail_drain {
            Err("old answers are still cached".into())
        } else {
            Ok(())
        }
    }
}

#[derive(Default)]
struct Store {
    saved: Option<Vec<u8>>,
    fail_at_intent: bool,
    fail_at_complete: bool,
}

impl JournalStore for Store {
    fn checkpoint(&mut self, journal: &Journal) -> Result<(), String> {
        if self.fail_at_complete && journal.mode() == Mode::Complete {
            return Err("cannot checkpoint completion".into());
        }
        if self.fail_at_intent
            && journal
                .states()
                .iter()
                .any(|state| matches!(state, StepState::Submitting { .. }))
        {
            return Err("storage unavailable".into());
        }
        self.saved = Some(serde_json::to_vec(journal).unwrap());
        Ok(())
    }
}

#[test]
fn estate_publishes_last_and_repeated_apply_is_read_only() {
    let manifest = manifest();
    let publication = manifest.publication.clone();
    let plan = Plan::build(manifest).unwrap();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture::default();
    let mut store = Store::default();
    let mut coordinator = Coordinator::new(&plan, &mut backend, &mut store);
    coordinator.apply(&mut journal).unwrap();
    coordinator.apply(&mut journal).unwrap();
    assert_eq!(journal.mode(), Mode::Complete);
    assert_eq!(backend.writes.len(), plan.steps().len());
    assert_eq!(backend.writes.last(), Some(&(publication, false)));
}

#[test]
fn estate_blocks_bad_plan_and_never_writes_without_persisted_intent() {
    let mut invalid = manifest();
    invalid.sites.pop();
    assert!(Plan::build(invalid).is_err());
    let plan = Plan::build(manifest()).unwrap();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture::default();
    let mut store = Store {
        fail_at_intent: true,
        ..Store::default()
    };
    assert!(matches!(
        Coordinator::new(&plan, &mut backend, &mut store).apply(&mut journal),
        Err(Error::Storage(_))
    ));
    assert_eq!(backend.writes.len(), 0);
}

#[test]
fn estate_reconciles_lost_response_and_protects_its_dependencies() {
    let manifest = manifest();
    let west = manifest.sites[0].listener.clone();
    let publication = manifest.publication.clone();
    let plan = Plan::build(manifest).unwrap();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture {
        fail: Some(west.clone()),
        fail_after_apply: true,
        ..Fixture::default()
    };
    let mut store = Store::default();
    let result = Coordinator::new(&plan, &mut backend, &mut store).apply(&mut journal);
    assert!(matches!(result, Err(Error::ApplyFailed { pending, .. }) if pending.contains(&west)));
    assert!(
        !backend
            .writes
            .iter()
            .any(|(id, undo)| !undo && id == &publication)
    );
    assert!(
        !backend
            .writes
            .iter()
            .any(|(id, undo)| *undo && id.authority == "west")
    );
    let mut resumed = serde_json::from_slice(store.saved.as_ref().unwrap()).unwrap();
    backend.unavailable = None;
    assert_eq!(
        Coordinator::new(&plan, &mut backend, &mut store)
            .rollback(&mut resumed)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(resumed.mode(), Mode::RolledBack);
    assert_eq!(
        backend
            .writes
            .iter()
            .filter(|(id, undo)| id == &west && !undo)
            .count(),
        1
    );
}

#[test]
fn virtual_transaction_restores_ltm_after_a_rejected_wide_ip_change() {
    let manifest = manifest();
    let listener = manifest.sites[0].listener.clone();
    let publication = manifest.publication.clone();
    let plan = Plan::build(manifest).unwrap();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture {
        fail: Some(publication.clone()),
        ..Fixture::default()
    };
    let old_listener = json!({"value": "previous listener"});
    backend.values.insert(
        listener.clone(),
        Observation::Present {
            revision: "old".into(),
            owner: Some("checkout".into()),
            value: old_listener.clone(),
            restorable: true,
        },
    );
    let mut store = Store::default();
    let result = VirtualTransaction::new(&plan, &mut backend, &mut store).apply(&mut journal);

    assert!(matches!(result, Err(Error::ApplyFailed { pending, .. }) if pending.is_empty()));
    assert_eq!(journal.mode(), Mode::RolledBack);
    let attempted_publication = backend
        .writes
        .iter()
        .position(|(id, _)| id == &publication)
        .unwrap();
    assert!(backend.writes[..attempted_publication].contains(&(listener.clone(), false)));
    assert!(backend.writes[attempted_publication + 1..].contains(&(listener.clone(), true)));
    assert!(
        matches!(&backend.values[&listener], Observation::Present { value, .. } if *value == old_listener)
    );
    assert!(!backend.values.contains_key(&publication));
}

#[test]
fn estate_withdraws_publication_and_waits_for_drain_before_restoring_sites() {
    let manifest = manifest();
    let publication = manifest.publication.clone();
    let plan = Plan::build(manifest).unwrap();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture {
        fail_drain: true,
        ..Fixture::default()
    };
    let mut store = Store::default();
    let mut coordinator = Coordinator::new(&plan, &mut backend, &mut store);
    coordinator.apply(&mut journal).unwrap();
    let pending = coordinator.rollback(&mut journal).unwrap();
    assert_eq!(pending.len(), plan.steps().len());
    assert_eq!(backend.writes.len(), plan.steps().len() + 1);
    assert_eq!(backend.writes.last(), Some(&(publication.clone(), true)));
    backend.fail_drain = false;
    assert_eq!(
        Coordinator::new(&plan, &mut backend, &mut store)
            .rollback(&mut journal)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        backend
            .writes
            .iter()
            .filter(|(id, undo)| id == &publication && *undo)
            .count(),
        1
    );
}

#[test]
fn retirement_rechecks_ownership_and_incoming_references_before_sweeping() {
    let manifest = manifest();
    let authority = &manifest.authorities["east"];
    let pool = object("east", Kind::Pool, "/Common/old", &[]).id;
    let virtual_id = object("east", Kind::Virtual, "/Common/old", &[]).id;
    let observed = Observation::Present {
        revision: "1".into(),
        owner: Some("checkout".into()),
        value: json!({}),
        restorable: true,
    };
    let old = RetirementObject {
        observation: observed.clone(),
        references: BTreeSet::new(),
        eligible_after: Some(5),
    };
    let listener = RetirementObject {
        references: BTreeSet::from([pool.clone()]),
        ..old.clone()
    };
    let mut inventory = RetirementInventory {
        complete: true,
        roots: BTreeSet::new(),
        objects: BTreeMap::from([(pool, old), (virtual_id.clone(), listener)]),
    };
    let candidates = Retirement::preview(&inventory, "checkout", 5);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].object, virtual_id);
    let mut backend = Fixture {
        values: BTreeMap::from([(virtual_id.clone(), observed)]),
        ..Fixture::default()
    };
    inventory.roots.insert(virtual_id);
    assert_eq!(
        Retirement::sweep_one(
            &candidates[0],
            &inventory,
            5,
            authority,
            &mut backend,
            |_| panic!("protected object")
        )
        .unwrap(),
        SweepResult::Refused
    );
    inventory.roots.clear();
    assert_eq!(
        Retirement::sweep_one(
            &candidates[0],
            &inventory,
            5,
            authority,
            &mut backend,
            |_| Ok(())
        )
        .unwrap(),
        SweepResult::Removed
    );
    assert_eq!(
        Retirement::sweep_one(
            &candidates[0],
            &inventory,
            5,
            authority,
            &mut backend,
            |_| panic!("already absent")
        )
        .unwrap(),
        SweepResult::AlreadyAbsent
    );
}

#[test]
fn estate_rechecks_site_health_at_publication_and_reverses_safe_work() {
    let manifest = manifest();
    let east = manifest.sites[1].listener.clone();
    let publication = manifest.publication.clone();
    let plan = Plan::build(manifest).unwrap();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture {
        fail_at_barrier: Some(east),
        ..Fixture::default()
    };
    let mut store = Store::default();
    let result = Coordinator::new(&plan, &mut backend, &mut store).apply(&mut journal);
    assert!(matches!(result, Err(Error::ApplyFailed { pending, .. }) if pending.is_empty()));
    assert_eq!(journal.mode(), Mode::RolledBack);
    assert!(!backend.writes.iter().any(|(id, _)| id == &publication));
    assert!(backend.values.values().all(Observation::is_absent));
}

#[test]
fn an_unknown_site_blocks_publication_in_the_preview() {
    use tcl_bigip_rest::estate::PreviewAction;
    let manifest = manifest();
    let west = manifest.sites[0].listener.clone();
    let plan = Plan::build(manifest).unwrap();
    let mut observed = plan
        .steps()
        .iter()
        .map(|step| (step.object.id.clone(), absent("0")))
        .collect::<BTreeMap<_, _>>();
    observed.remove(&west);
    let steps = plan.preview(&observed);
    let publication = steps.last().unwrap();
    assert!(publication.activation);
    assert_eq!(publication.action, PreviewAction::Blocked);
    assert_eq!(publication.reason, Some("a dependency is blocked"));
}

#[test]
fn same_baseline_contenders_share_one_fence_without_using_their_desired_state() {
    let source = manifest();
    let target = &source.objects[0].id;
    let authority = &source.authorities[&target.authority];
    let baseline = absent("epoch-12");
    let first = json!({"value": "a"});
    let second = json!({"value": "b"});
    let first_change = CheckedChange {
        object: target,
        expected: &baseline,
        owner: "checkout",
        change: Change::Ensure(&first),
    };
    let second_change = CheckedChange {
        object: target,
        expected: &baseline,
        owner: "other-plan",
        change: Change::Ensure(&second),
    };
    assert_eq!(
        first_change.cooperative_fence().unwrap(),
        second_change.cooperative_fence().unwrap()
    );
    let mut backend = Fixture {
        values: BTreeMap::from([(target.clone(), baseline.clone())]),
        ..Fixture::default()
    };
    assert_eq!(backend.write(authority, first_change), WriteResult::Applied);
    assert_eq!(
        backend.write(authority, second_change),
        WriteResult::Refused("duplicate fence".into())
    );
    assert_eq!(backend.writes.len(), 1);
    let next = absent("epoch-13");
    assert_ne!(
        first_change.cooperative_fence().unwrap(),
        CheckedChange {
            expected: &next,
            ..first_change
        }
        .cooperative_fence()
        .unwrap()
    );
}

#[test]
fn create_requires_an_authoritative_absence_epoch() {
    let plan = Plan::build(manifest()).unwrap();
    let target = plan.steps()[0].object.id.clone();
    let mut journal = Journal::new(&plan);
    let mut backend = Fixture {
        values: BTreeMap::from([(target, Observation::Absent)]),
        ..Fixture::default()
    };
    let mut store = Store::default();
    let result = Coordinator::new(&plan, &mut backend, &mut store).apply(&mut journal);
    assert!(
        matches!(result, Err(Error::ApplyFailed { cause, .. }) if cause.to_string().contains("absence epoch"))
    );
    assert_eq!(backend.writes.len(), 0);
}

#[cfg(unix)]
mod durable {
    use std::{
        fs,
        os::unix::fs::DirBuilderExt,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    use tcl_bigip_rest::estate::{DurableJournal, JournalError};

    use super::{Error, Fixture, Mode, Observation, Plan, manifest};

    struct Directory(PathBuf);

    impl Directory {
        fn private() -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let number = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("tcl-lsp-estate-{}-{number}", std::process::id()));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn encrypted_checkpoint_survives_reopen_and_rejects_another_key() {
        let dir = Directory::private();
        let mut proposal = manifest();
        let secret = "sentinel-test-only-config-value";
        proposal.objects[2].desired["password"] = serde_json::json!(secret);
        let plan = Plan::build(proposal.clone()).unwrap();
        let mut backend = Fixture::default();
        let key = [4; 32];
        {
            let mut store = DurableJournal::open(&dir.0, &plan, &key).unwrap();
            assert!(DurableJournal::open(&dir.0, &plan, &key).is_err());
            store.apply(&mut backend).unwrap();
            assert_eq!(store.journal().mode(), Mode::Complete);
        }
        let bytes = fs::read(dir.0.join("estate-journal.redb")).unwrap();
        assert!(
            !bytes
                .windows(secret.len())
                .any(|window| window == secret.as_bytes())
        );
        assert!(matches!(
            DurableJournal::open(&dir.0, &plan, &[5; 32]),
            Err(JournalError::Authentication)
        ));
        proposal.objects[2].desired["password"] = serde_json::json!("changed under same revision");
        let changed = Plan::build(proposal).unwrap();
        assert!(matches!(
            DurableJournal::open(&dir.0, &changed, &key),
            Err(JournalError::WrongPlan)
        ));
        let mut resumed = DurableJournal::open(&dir.0, &plan, &key).unwrap();
        assert_eq!(resumed.journal().mode(), Mode::Complete);
        resumed.apply(&mut backend).unwrap();
        assert_eq!(backend.writes.len(), plan.steps().len());
    }

    #[test]
    fn unresolved_journal_keeps_claims_until_rollback_finishes() {
        let dir = Directory::private();
        let proposal = manifest();
        let west = proposal.sites[0].listener.clone();
        let plan = Plan::build(proposal.clone()).unwrap();
        let mut backend = Fixture {
            fail: Some(west),
            fail_after_apply: true,
            ..Fixture::default()
        };
        let key = [7; 32];
        {
            let mut store = DurableJournal::open(&dir.0, &plan, &key).unwrap();
            assert!(
                matches!(store.apply(&mut backend), Err(Error::ApplyFailed { pending, .. }) if !pending.is_empty())
            );
        }
        let mut competing = proposal;
        competing.revision = "r2".into();
        let competing = Plan::build(competing).unwrap();
        assert!(matches!(
            DurableJournal::open(&dir.0, &competing, &key),
            Err(JournalError::AuthorityClaimed(_))
        ));
        backend.unavailable = None;
        {
            let mut resumed = DurableJournal::open(&dir.0, &plan, &key).unwrap();
            assert_eq!(resumed.journal().mode(), Mode::Rollback);
            assert_eq!(resumed.rollback(&mut backend).unwrap().len(), 0);
            assert_eq!(resumed.journal().mode(), Mode::RolledBack);
            assert!(backend.values.values().all(Observation::is_absent));
        }
        assert!(DurableJournal::open(&dir.0, &competing, &key).is_ok());
    }

    #[test]
    fn journal_refuses_shared_directories_and_symlinked_databases() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = Directory::private();
        let untrusted = dir.0.join("shared");
        fs::create_dir(&untrusted).unwrap();
        fs::set_permissions(&untrusted, fs::Permissions::from_mode(0o755)).unwrap();
        let plan = Plan::build(manifest()).unwrap();
        assert!(matches!(
            DurableJournal::open(&untrusted, &plan, &[8; 32]),
            Err(JournalError::InsecureStorage)
        ));
        let destination = dir.0.join("untouched");
        fs::write(&destination, b"sentinel").unwrap();
        symlink(&destination, dir.0.join("estate-journal.redb")).unwrap();
        assert!(DurableJournal::open(&dir.0, &plan, &[8; 32]).is_err());
        assert_eq!(fs::read(destination).unwrap(), b"sentinel");
    }
}

fn bind_workers<'a>(
    manifest: &Manifest,
    workers: &'a mut BTreeMap<String, Fixture>,
) -> tcl_bigip_rest::estate::Router<'a> {
    let mut router = tcl_bigip_rest::estate::Router::default();
    for (id, worker) in workers {
        router
            .bind(id.clone(), manifest.authorities[id].clone(), worker)
            .unwrap();
    }
    router
}

#[test]
fn estate_router_blocks_a_denied_plan_then_compensates_a_failed_dns_commit() {
    let manifest = manifest();
    let dns_id = manifest.publication.authority.clone();
    let plan = Plan::build(manifest.clone()).unwrap();
    let mut workers: BTreeMap<_, _> = manifest
        .authorities
        .keys()
        .map(|id| (id.clone(), Fixture::default()))
        .collect();
    workers.get_mut(&dns_id).unwrap().denied = Some(manifest.publication.clone());
    let mut store = Store::default();
    {
        let mut router = bind_workers(&manifest, &mut workers);
        let errors = Coordinator::new(&plan, &mut router, &mut store)
            .check()
            .unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].to_string().contains("principal cannot perform"));
    }
    assert!(store.saved.is_none());
    assert!(workers.values().all(|worker| worker.writes.is_empty()));

    let dns = workers.get_mut(&dns_id).unwrap();
    dns.denied = None;
    dns.fail = Some(manifest.publication.clone());
    let mut journal = Journal::new(&plan);
    {
        let mut router = bind_workers(&manifest, &mut workers);
        let error = Coordinator::new(&plan, &mut router, &mut store)
            .apply(&mut journal)
            .unwrap_err();
        assert!(matches!(error, Error::ApplyFailed { pending, .. } if pending.is_empty()));
    }
    assert_eq!(journal.mode(), Mode::RolledBack);
    for site in ["east", "west"] {
        let worker = &workers[site];
        let operations: Vec<_> = worker
            .writes
            .iter()
            .map(|(id, undo)| (id.kind, *undo))
            .collect();
        assert_eq!(
            operations,
            [
                (Kind::Pool, false),
                (Kind::Virtual, false),
                (Kind::Virtual, true),
                (Kind::Pool, true),
            ]
        );
        assert!(worker.values.values().all(Observation::is_absent));
    }
}
