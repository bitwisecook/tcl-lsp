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

mod archive_cases;
mod route_cases;
mod tmsh_cases;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::Duration;

use serde_json::{Value, json};
use tcl_bigip::{
    schema::{
        CapabilityEvidence, CapabilityKey, DriverDialect, Operation, TargetDialect,
        default_registry,
    },
    value::{ListEdit, ObjectPath},
};
use tcl_bigip_rest::api::{Api, TransactionId};
use tcl_bigip_rest::appliance::{Appliance, Error, Outcome, TransactionWait};
use tcl_bigip_rest::http::{Request, Response};
use tcl_bigip_rest::transport::{self, Transport};

const RULE: &str = "/Common/sub/rule";
const RULE_PATH: &str = "/mgmt/tm/ltm/rule/~Common~sub~rule";
const TX: &str = "/mgmt/tm/transaction";
const TX_ID: &str = "/mgmt/tm/transaction/42";

struct Step {
    method: &'static str,
    path: &'static str,
    payload: Option<Value>,
    coordination: Option<u64>,
    if_match: Option<&'static str>,
    reply: Result<Response<Vec<u8>>, transport::Error>,
    request_range: Option<&'static str>,
}

impl Step {
    fn json(method: &'static str, path: &'static str, payload: &Value) -> Self {
        Self {
            method,
            path,
            payload: None,
            coordination: None,
            if_match: None,
            reply: Ok(Response::new(payload.to_string().into_bytes())),
            request_range: None,
        }
    }

    fn coordinated(mut self, id: u64, if_match: Option<&'static str>) -> Self {
        self.coordination = Some(id);
        self.if_match = if_match;
        self
    }

    fn sending(mut self, payload: Value) -> Self {
        self.payload = Some(payload);
        self
    }
}

struct Script(RefCell<VecDeque<Step>>, &'static str, bool);

impl Script {
    fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self(RefCell::new(steps.into_iter().collect()), "fixture-1", true)
    }
}

impl Transport for &Script {
    fn fixture_identity(&self) -> Option<&str> {
        Some(self.1)
    }

    fn fixture_if_match(&self) -> bool {
        self.2
    }

    fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, transport::Error> {
        let step = self
            .0
            .borrow_mut()
            .pop_front()
            .expect("unexpected REST request");
        assert_eq!(request.method().as_str(), step.method);
        assert_eq!(request.uri().to_string(), step.path);
        assert_eq!(
            request
                .headers()
                .get("content-range")
                .and_then(|value| value.to_str().ok()),
            step.request_range
        );
        let coordination = request
            .headers()
            .get("x-f5-rest-coordination-id")
            .map(|value| value.to_str().unwrap().parse::<u64>().unwrap());
        assert_eq!(coordination, step.coordination);
        let if_match = request
            .headers()
            .get("if-match")
            .map(|value| value.to_str().unwrap());
        assert_eq!(if_match, step.if_match);
        if let Some(expected) = step.payload {
            assert_eq!(
                serde_json::from_slice::<Value>(request.body()).unwrap(),
                expected
            );
        } else {
            assert_eq!(request.body().as_slice(), b"");
        }
        step.reply
    }
}

fn current(source: &str, generation: u32, etag: &'static str) -> Step {
    let mut step = Step::json(
        "GET",
        RULE_PATH,
        &json!({
            "kind": "tm:ltm:rule:rulestate", "fullPath": RULE, "apiAnonymous": source, "generation": generation,
        }),
    );
    step.reply
        .as_mut()
        .unwrap()
        .headers_mut()
        .insert("etag", etag.parse().unwrap());
    step
}

fn tx(method: &'static str, path: &'static str, state: &str) -> Step {
    Step::json(method, path, &json!({"transId": 42, "state": state}))
}

fn stage() -> Step {
    Step::json(
        "PATCH",
        RULE_PATH,
        &json!({"evalOrder": 1, "commandId": 1, "body": {"apiAnonymous": "new"}}),
    )
    .sending(json!({"apiAnonymous": "new"}))
    .coordinated(42, Some(r#""before""#))
}

fn wait() -> TransactionWait {
    TransactionWait {
        timeout: Duration::from_secs(1),
        poll_interval: Duration::ZERO,
        ..TransactionWait::default()
    }
}

#[test]
fn commit_rechecks_and_rereads_then_repeat_is_noop() {
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
        tx("POST", TX, "STARTED").sending(json!({})),
        stage(),
        current("old", 1, "\"before\""),
        tx("PATCH", TX_ID, "VALIDATING").sending(json!({"state": "VALIDATING"})),
        tx("GET", TX_ID, "COMPLETED"),
        current("new", 2, "\"after\""),
        current("new", 2, "\"after\""),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert_eq!(
        appliance
            .ensure_rule_source(&baseline, "new", &wait())
            .unwrap(),
        Outcome::Applied(TransactionId(42))
    );
    assert_eq!(
        appliance
            .ensure_rule_source(&baseline, "new", &wait())
            .unwrap(),
        Outcome::Unchanged
    );
    assert!(script.0.borrow().is_empty());
}

#[test]
fn concurrent_change_discards_unsubmitted_transaction() {
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
        tx("POST", TX, "STARTED").sending(json!({})),
        stage(),
        current("other writer", 2, "\"other\""),
        tx("DELETE", TX_ID, "ROLLED_BACK"),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert!(matches!(
        appliance.ensure_rule_source(&baseline, "new", &wait()),
        Err(Error::Unsubmitted { cause, discard: None, .. }) if matches!(*cause, Error::Conflict(_))
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn unverified_precondition_blocks_mutation_even_with_an_etag() {
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
    ]);
    let script = Script(script.0, script.1, false);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert!(matches!(
        appliance.ensure_rule_source(&baseline, "new", &wait()),
        Err(Error::Unprotected(_))
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn missing_commit_acknowledgement_is_rechecked_without_resubmitting() {
    let mut commit = tx("PATCH", TX_ID, "VALIDATING").sending(json!({"state": "VALIDATING"}));
    commit.reply = Err(transport::Error::Exchange("response lost".into()));
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
        tx("POST", TX, "STARTED").sending(json!({})),
        stage(),
        current("old", 1, "\"before\""),
        commit,
        tx("GET", TX_ID, "COMPLETED"),
        current("new", 2, "\"after\""),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert_eq!(
        appliance
            .ensure_rule_source(&baseline, "new", &wait())
            .unwrap(),
        Outcome::Applied(TransactionId(42))
    );
    assert!(script.0.borrow().is_empty());
}

#[test]
fn attachment_recheck_uses_the_ordered_list_and_sends_only_rules() {
    const VIRTUAL: &str = "/mgmt/tm/ltm/virtual/~Common~vs";
    let read = |rules: &[String]| {
        let mut step = Step::json(
            "GET",
            "/mgmt/tm/ltm/virtual/~Common~vs?$select=fullPath,generation,rules",
            &json!({"fullPath": "/Common/vs", "generation": 1, "rules": rules}),
        );
        step.reply
            .as_mut()
            .unwrap()
            .headers_mut()
            .insert("etag", "\"before\"".parse().unwrap());
        step
    };
    let baseline = ["/Common/a".into(), "/Common/b".into()];
    let reversed = ["/Common/b".into(), "/Common/a".into()];
    let queue = Step::json(
        "PATCH",
        VIRTUAL,
        &json!({"evalOrder": 1, "commandId": 1, "body": {"rules": reversed}}),
    )
    .sending(json!({"rules": reversed}))
    .coordinated(42, Some(r#""before""#));
    let script = Script::new([
        read(&baseline),
        read(&baseline),
        tx("POST", TX, "STARTED").sending(json!({})),
        queue,
        read(&baseline),
        tx("PATCH", TX_ID, "COMPLETED").sending(json!({"state": "VALIDATING"})),
        read(&reversed),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let expected = appliance.attachments("/Common/vs").unwrap();
    assert_eq!(
        appliance
            .edit_attachments(
                &expected,
                &ListEdit::ReplaceAll(
                    reversed
                        .iter()
                        .map(|path| ObjectPath::parse_qualified(path).unwrap())
                        .collect(),
                ),
                &wait(),
            )
            .unwrap(),
        Outcome::Applied(TransactionId(42)),
    );
    assert!(script.0.borrow().is_empty());
}

#[test]
fn attachment_edits_preserve_order_and_plan_exact_inverses() {
    let script = Script::new([Step::json(
        "GET",
        "/mgmt/tm/ltm/virtual/~Common~vs?$select=fullPath,generation,rules",
        &json!({"fullPath": "/Common/vs", "generation": 1, "rules": ["/Common/a", "/Common/app/b"]}),
    )]);
    let appliance = Appliance::new(Api::new(&script));
    let snapshot = appliance.attachments("/Common/vs").unwrap();
    let a = ObjectPath::parse_qualified("/Common/a").unwrap();
    let b = ObjectPath::parse_qualified("/Common/app/b").unwrap();
    let c = ObjectPath::parse_qualified("/Common/c").unwrap();
    for (edit, after) in [
        (
            ListEdit::Add(vec![b.clone(), c.clone()]),
            vec![a.clone(), b.clone(), c],
        ),
        (ListEdit::Remove(vec![a.clone()]), vec![b.clone()]),
        (
            ListEdit::ReplaceAll(vec![b.clone(), a.clone()]),
            vec![b.clone(), a.clone()],
        ),
        (ListEdit::ReplaceAll(vec![]), vec![]),
    ] {
        let plan = appliance.plan_attachment_edit(&snapshot, &edit).unwrap();
        assert!(plan.changed());
        assert_eq!(plan.after, after);
        assert_eq!(plan.reverse().after, [a.clone(), b.clone()]);
    }
    let no_op = appliance
        .plan_attachment_edit(&snapshot, &ListEdit::Add(vec![b]))
        .unwrap();
    assert!(!no_op.changed());
    assert!(script.0.borrow().is_empty());
}

fn local_device(machine: &str) -> [Step; 2] {
    [
        Step::json(
            "GET",
            "/mgmt/tm/sys/version",
            &json!({"entries": {"version": {"nestedStats": {"entries": {
                "Version": {"description":"21.1.0.1"}, "Build": {"description":"0.0.26"}
            }}}}}),
        ),
        Step::json(
            "GET",
            "/mgmt/tm/cm/device",
            &json!({"items": [{"selfDevice":true, "machineId":machine}]}),
        ),
    ]
}

#[test]
fn managed_read_preserves_rest_denial_and_delivery() {
    use tcl_bigip_rest::{
        api::Class,
        lifecycle::{Kind, ObjectId},
        managed::ReadDriver,
        transport::Delivery,
    };
    let denied = answered(
        "GET",
        RULE_PATH,
        400,
        &json!({"code":400, "apiError":3, "message":"01070822:3: Access Denied"}),
    );
    let script = Script::new(
        local_device("lab")
            .into_iter()
            .chain(local_device("lab"))
            .chain([denied]),
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let object = ObjectId {
        authority: "east".into(),
        partition: "Common".into(),
        kind: Kind::Rule,
        name: RULE.into(),
    };
    let error = appliance
        .observe("machineId:lab", &object, &json!({"apiAnonymous":""}))
        .unwrap_err();
    assert_eq!(error.class(), Some(Class::Denied));
    assert_eq!(error.delivery(), Some(Delivery::Answered));
    assert!(error.to_string().contains("Access Denied"));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn rest_attachment_evidence_uses_the_connected_release_and_build() {
    let selected = || {
        let mut response = Step::json(
            "GET",
            "/mgmt/tm/ltm/virtual/~Common~vs?$select=fullPath,generation,rules",
            &json!({"fullPath":"/Common/vs", "rules":["/Common/r"], "generation":1}),
        );
        response
            .reply
            .as_mut()
            .unwrap()
            .headers_mut()
            .insert("etag", r#""before""#.parse().unwrap());
        response
    };
    let script = Script(
        RefCell::new(
            local_device("lab")
                .into_iter()
                .chain([selected(), selected()])
                .collect(),
        ),
        "unused",
        false,
    );
    let appliance = Appliance::connect(Api::new(&script)).unwrap();
    let snapshot = appliance.attachments("/Common/vs").unwrap();
    let edit = ListEdit::Add(vec![ObjectPath::parse_qualified("/Common/r2").unwrap()]);
    let add = appliance.plan_attachment_edit(&snapshot, &edit).unwrap();
    assert!(matches!(
        appliance.attachment_edit_evidence(&add),
        CapabilityEvidence::Observed { .. }
    ));
    let clear = appliance
        .plan_attachment_edit(&snapshot, &ListEdit::ReplaceAll(vec![]))
        .unwrap();
    assert_eq!(
        appliance.attachment_edit_evidence(&clear),
        CapabilityEvidence::Capture
    );
    assert!(matches!(
        appliance.edit_attachments(&snapshot, &edit, &wait()),
        Err(Error::Unprotected(_))
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn rest_evidence_is_not_inherited_by_other_targets() {
    let key = CapabilityKey {
        kind: "ltm_virtual",
        property: Some("rules"),
        operation: Operation::ReplaceAll,
    };
    let target = TargetDialect {
        release: "21.1.0.1",
        build: Some("0.0.26"),
        driver: DriverDialect::Rest { api_version: None },
    };
    let registry = default_registry();
    assert!(matches!(
        registry.operation_evidence(target, key),
        CapabilityEvidence::Observed { .. }
    ));
    for other in [
        TargetDialect {
            release: "21.1.0",
            ..target
        },
        TargetDialect {
            build: Some("0.0.27"),
            ..target
        },
        TargetDialect {
            build: None,
            ..target
        },
        TargetDialect {
            driver: DriverDialect::Rest {
                api_version: Some("21.1.0.1"),
            },
            ..target
        },
        TargetDialect {
            driver: DriverDialect::Tmsh,
            ..target
        },
        TargetDialect {
            driver: DriverDialect::Archive,
            ..target
        },
    ] {
        assert_eq!(
            registry.operation_evidence(other, key),
            CapabilityEvidence::Capture
        );
    }
}

#[test]
fn a_completed_commit_with_mismatched_readback_is_superseded() {
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
        tx("POST", TX, "STARTED").sending(json!({})),
        stage(),
        current("old", 1, "\"before\""),
        tx("PATCH", TX_ID, "COMPLETED").sending(json!({"state": "VALIDATING"})),
        current("other writer", 3, "\"other\""),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert!(matches!(
        appliance.ensure_rule_source(&baseline, "new", &wait()),
        Ok(Outcome::Superseded(TransactionId(42)))
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn raw_transport_rejects_absolute_and_network_relative_urls() {
    let client = transport::Client::new(
        "example.invalid:443",
        transport::Authentication::Token("some-token"),
        &transport::Options::default(),
    )
    .unwrap();
    for uri in [
        "https://elsewhere.invalid/mgmt/tm/ltm/rule",
        "//elsewhere.invalid/path",
    ] {
        let request = Request::builder().uri(uri).body(Vec::new()).unwrap();
        assert!(matches!(
            client.send(request),
            Err(transport::Error::Request(_))
        ));
    }
}

fn answered(method: &'static str, path: &'static str, status: u16, body: &Value) -> Step {
    let mut step = Step::json(method, path, body);
    *step.reply.as_mut().unwrap().status_mut() = status.try_into().unwrap();
    step
}

#[test]
fn answered_compile_error_survives_without_polling_the_missing_transaction() {
    const MESSAGE: &str = "transaction failed:01070151:3: Rule [/Common/r] error: /Common/r:3: error: [undefined procedure: foo][foo]";
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
        tx("POST", TX, "STARTED").sending(json!({})),
        stage(),
        current("old", 1, "\"before\""),
        answered(
            "PATCH",
            TX_ID,
            400,
            &json!({"code": 400, "message": MESSAGE, "apiError": 26_214_401}),
        )
        .sending(json!({"state": "VALIDATING"})),
        answered(
            "GET",
            TX_ID,
            404,
            &json!({"code": 404, "message": "Transaction 7 not found"}),
        ),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    let error = appliance
        .ensure_rule_source(&baseline, "new", &wait())
        .unwrap_err();
    let Error::Rejected {
        source: Some(tcl_bigip_rest::api::Error::Appliance(error)),
        ..
    } = error
    else {
        panic!("lost commit error: {error}");
    };
    assert_eq!(error.class, tcl_bigip_rest::api::Class::Rejected);
    assert_eq!(error.delivery, transport::Delivery::Answered);
    assert_eq!(error.status.as_u16(), 400);
    assert_eq!(error.api_error, Some(26_214_401));
    assert_eq!(error.mcpd.unwrap().code, "01070151");
    assert_eq!(error.message, MESSAGE);
    assert_eq!(script.0.borrow().len(), 1);
}

#[test]
fn selected_virtual_without_rules_is_empty_and_retains_warning() {
    let mut step = Step::json(
        "GET",
        "/mgmt/tm/ltm/virtual/~Common~vs?$select=fullPath,generation,rules",
        &json!({"fullPath": "/Common/vs", "pool": "/Common/p"}),
    );
    step.reply
        .as_mut()
        .unwrap()
        .headers_mut()
        .insert("x-f5-api-status", "DEPRECATED_PROPERTY".parse().unwrap());
    let script = Script::new([step]);
    let snapshot = Appliance::new(Api::new(&script))
        .attachments("/Common/vs")
        .unwrap();
    assert_eq!(snapshot.value().as_slice(), [] as [String; 0]);
    assert_eq!(snapshot.warning().unwrap(), "DEPRECATED_PROPERTY");
}

#[test]
fn log_empty_and_role_denial_use_transcript_signatures() {
    use tcl_bigip_rest::api::Class;
    use tcl_bigip_rest::http::{HeaderMap, Method};
    let script = Script::new([
        answered("GET", "/mgmt/tm/sys/log/ltm/stats", 400, &json!({"code": 400, "message": "No log message found that matches query. File may be empty\n", "apiError": 3})),
        answered("PATCH", "/mgmt/tm/ltm/virtual/~Common~vs", 400, &json!({"code": 400, "message": "\"virtual\" unexpected argument", "apiError": 26_214_401}))
            .sending(json!({"rules": []})).coordinated(42, None),
        answered("GET", TX_ID, 401, &json!({"code": 401, "message": "Authentication failed: Password expired. Update password via /mgmt/shared/authz/users.", "kind": ":resterrorresponse"})),
        answered("DELETE", TX_ID, 404, &json!({"code": 404, "message": "Transaction 42 not found"})),
    ]);
    let api = Api::new(&script);
    let id = TransactionId(42);
    assert_eq!(api.ltm_log("").unwrap(), None);
    assert_eq!(
        api.enqueue(
            id,
            Method::PATCH,
            "/mgmt/tm/ltm/virtual/~Common~vs",
            &json!({"rules": []}),
            HeaderMap::new()
        )
        .unwrap_err()
        .class(),
        Some(Class::Denied)
    );
    assert_eq!(
        api.transaction_state(id).unwrap_err().class(),
        Some(Class::Unauthenticated)
    );
    assert_eq!(
        api.discard(id).unwrap_err().class(),
        Some(Class::Unrecognised)
    );
}

#[test]
fn lab_object_with_generation_but_no_etag_refuses_a_guarded_write() {
    let lab_readback = || {
        Step::json(
            "GET",
            RULE_PATH,
            &json!({"kind": "tm:ltm:rule:rulestate", "fullPath": RULE, "generation": 115_612, "apiAnonymous": "baseline"}),
        )
    };
    let script = Script::new([lab_readback(), lab_readback()]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert_eq!(baseline.generation(), Some(115_612));
    assert!(matches!(
        appliance.ensure_rule_source(
            &baseline,
            "changed",
            &wait(),
        ),
        Err(Error::Unprotected(path)) if path == RULE
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn protocol_can_queue_two_operations_under_one_lab_transaction() {
    use tcl_bigip_rest::api::TransactionState;
    use tcl_bigip_rest::http::{HeaderMap, Method};

    const ID: u64 = 1_796_753_152_611_753;
    const TRANSACTION: &str = "/mgmt/tm/transaction/1796753152611753";
    const VIRTUAL: &str = "/mgmt/tm/ltm/virtual/~Common~vs";
    let rule = json!({"apiAnonymous": "control queued"});
    let virtual_update = json!({"description": "control queued"});
    let started =
        json!({"transId": ID, "state": "STARTED", "failureReason": "", "validateOnly": false});
    let completed =
        json!({"transId": ID, "state": "COMPLETED", "failureReason": "", "validateOnly": false});
    let script = Script::new([
        Step::json("POST", TX, &started).sending(json!({})),
        Step::json(
            "PATCH",
            RULE_PATH,
            &json!({"evalOrder": 1, "commandId": 1, "body": rule}),
        )
        .sending(rule.clone())
        .coordinated(ID, None),
        Step::json(
            "PATCH",
            VIRTUAL,
            &json!({"evalOrder": 2, "commandId": 2, "body": virtual_update}),
        )
        .sending(virtual_update.clone())
        .coordinated(ID, None),
        Step::json("PATCH", TRANSACTION, &completed).sending(json!({"state": "VALIDATING"})),
        Step::json("GET", TRANSACTION, &completed),
    ]);
    let api = Api::new(&script);
    let id = api.begin().unwrap();
    assert_eq!(id, TransactionId(ID));
    let first = api
        .enqueue_with_receipt(id, Method::PATCH, RULE_PATH, &rule, HeaderMap::new())
        .unwrap();
    let second = api
        .enqueue_with_receipt(
            id,
            Method::PATCH,
            VIRTUAL,
            &virtual_update,
            HeaderMap::new(),
        )
        .unwrap();
    assert_eq!(first.evaluation_order, 1);
    assert_eq!(second.command_id, 2);
    assert_eq!(
        tcl_bigip_rest::lifecycle::CooperativeFence::check_queue_order(first, second),
        Ok(())
    );
    assert_eq!(
        tcl_bigip_rest::lifecycle::CooperativeFence::check_queue_order(second, first),
        Err(tcl_bigip_rest::lifecycle::FenceError::UnverifiedOrder)
    );
    assert_eq!(api.commit(id).unwrap().state, TransactionState::Completed);
    assert_eq!(
        api.transaction_state(id).unwrap().state,
        TransactionState::Completed
    );
    assert!(script.0.borrow().is_empty());
}

const UCS_DOWNLOAD: &str = "/mgmt/shared/file-transfer/ucs-downloads/snapshot.ucs";

fn save_ucs() -> Step {
    Step::json(
        "POST",
        "/mgmt/tm/sys/ucs",
        &json!({"kind": "tm:sys:ucs:savestate", "command": "save", "name": "snapshot"}),
    )
    .sending(json!({"command": "save", "name": "snapshot"}))
}

fn ucs_download(
    request_range: &'static str,
    status: u16,
    bytes: &[u8],
    range: Option<&str>,
) -> Step {
    let mut response = Response::builder().status(status);
    if let Some(range) = range {
        response = response.header("content-range", range);
    }
    Step {
        method: "GET",
        path: UCS_DOWNLOAD,
        payload: None,
        coordination: None,
        if_match: None,
        reply: Ok(response.body(bytes.to_vec()).unwrap()),
        request_range: Some(request_range),
    }
}

#[test]
fn unrecognised_ucs_404_does_not_poll() {
    use tcl_bigip_rest::api::Class;
    use tcl_bigip_rest::appliance::{UcsCollectionError, UcsName};

    let script = Script::new([save_ucs(), ucs_download("0-0/0", 404, b"not ready", None)]);
    let appliance = Appliance::new(Api::new(&script));
    let name = UcsName::new("snapshot".into()).unwrap();
    assert!(
        matches!(appliance.collect_ucs(&name, &mut Vec::new(), 1024),
        Err(UcsCollectionError::Download { source, .. }) if source.class() == Some(Class::Unrecognised))
    );
    assert!(script.0.borrow().is_empty());
}

#[test]
fn partial_ucs_is_rejected_and_retrieval_can_resume_without_a_save() {
    use tcl_bigip_rest::appliance::{UcsCollectionError, UcsName};

    let script = Script::new([
        save_ucs(),
        ucs_download("0-0/0", 200, b"c", Some("0-0/8")),
        ucs_download("0-7/8", 200, b"half", Some("0-3/8")),
        ucs_download("0-0/0", 200, b"c", Some("0-0/8")),
        ucs_download("0-7/8", 200, b"complete", Some("0-7/8")),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let name = UcsName::new("snapshot".into()).unwrap();
    assert!(matches!(
        appliance.collect_ucs(&name, &mut Vec::new(), 1024),
        Err(UcsCollectionError::Download { name: attempted, .. }) if attempted == name,
    ));
    let mut file = Vec::new();
    assert_eq!(appliance.download_ucs(&name, &mut file, 1024).unwrap(), 8);
    assert_eq!(file, b"complete");
    assert!(script.0.borrow().is_empty());
}

#[test]
fn an_uncertain_ucs_save_preserves_the_name_without_resubmitting() {
    use tcl_bigip_rest::appliance::{UcsCollectionError, UcsName};

    let mut save = save_ucs();
    save.reply = Err(transport::Error::Exchange("lost response".into()));
    let script = Script::new([save]);
    let appliance = Appliance::new(Api::new(&script));
    assert!(UcsName::new("../snapshot.ucs".into()).is_err());
    let name = UcsName::new("snapshot".into()).unwrap();
    assert!(matches!(
        appliance.collect_ucs(&name, &mut Vec::new(), 1024),
        Err(UcsCollectionError::Save { name: attempted, source: tcl_bigip_rest::api::Error::Transport(transport::Error::Exchange(_)) }) if attempted == name,
    ));
    assert!(script.0.borrow().is_empty());
}

#[test]
fn snapshot_from_a_different_peer_is_refused_before_any_request() {
    let source = Script::new([current("old", 1, "\"before\"")]);
    let baseline = Appliance::new(Api::new(&source)).rule_source(RULE).unwrap();
    let peer = Script(RefCell::default(), "fixture-2", true);
    assert!(matches!(
        Appliance::new(Api::new(&peer)).ensure_rule_source(&baseline, "new", &wait()),
        Err(Error::WrongDevice(_))
    ));
}

#[test]
fn network_transport_refuses_live_mutations_before_connecting() {
    let client = transport::Client::new(
        "example.invalid:443",
        transport::Authentication::Anonymous,
        &transport::Options::default(),
    )
    .unwrap();
    let result = client.send(Request::patch(RULE_PATH).body(Vec::new()).unwrap());
    assert!(matches!(result, Err(transport::Error::MutationDisabled)));
}

#[test]
fn the_transfer_streams_multiple_chunks_and_caps_the_declared_total() {
    const CHUNK: usize = 1024 * 1024;
    let first = vec![b'a'; CHUNK];
    let script = Script::new([
        ucs_download("0-0/0", 200, b"a", Some("0-0/1048577")),
        ucs_download("0-1048575/1048577", 200, &first, Some("0-1048575/1048577")),
        ucs_download(
            "1048576-1048576/1048577",
            200,
            b"b",
            Some("1048576-1048576/1048577"),
        ),
        ucs_download("0-0/0", 200, b"a", Some("0-0/1048577")),
    ]);
    let api = Api::new(&script);
    let mut bytes = Vec::new();
    assert_eq!(
        api.download(UCS_DOWNLOAD, &mut bytes, 2 * u64::try_from(CHUNK).unwrap())
            .unwrap(),
        1_048_577
    );
    assert_eq!(&bytes[..CHUNK], &first);
    assert_eq!(bytes[CHUNK], b'b');
    let mut bytes = Vec::new();
    assert!(
        api.download(UCS_DOWNLOAD, &mut bytes, u64::try_from(CHUNK).unwrap())
            .is_err()
    );
    assert_eq!(bytes, [] as [u8; 0]);
    assert!(script.0.borrow().is_empty());
}

#[test]
fn response_signatures_replay_role_denials_and_reject_a_200_error_envelope() {
    use tcl_bigip_rest::api::{Class, ObjectRequest};
    use tcl_bigip_rest::http::Method;

    const PROFILER: &str = "/mgmt/tm/ltm/rule-profiler";
    const STATS: &str = "/mgmt/tm/ltm/rule-profiler/~Common~profiler/stats";
    let script = Script::new([
        answered(
            "POST",
            PROFILER,
            400,
            &json!({"code": 400, "message": "01070822:3: Access Denied: user (tclprobefu21_irm) does not have create access to object (rule_profiler)", "apiError": 3}),
        ),
        answered(
            "POST",
            PROFILER,
            401,
            &json!({"code": 401, "message": "user tclprobefu21_aped with role application-editor doesn't have access to start ltm rule-profiler", "apiError": 1}),
        ),
        answered(
            "GET",
            STATS,
            403,
            &json!({"code": 403, "message": "Operation is not allowed on component /ltm/rule-profiler.", "apiError": 1}),
        ),
        answered(
            "GET",
            RULE_PATH,
            200,
            &json!({"code": 400, "kind": ":resterrorresponse", "message": "embedded error", "apiError": 3, "fullPath": RULE}),
        ),
    ]);
    let api = Api::new(&script);
    for (method, path, kind, class) in [
        (
            Method::POST,
            PROFILER,
            "tm:ltm:rule-profiler:rule-profilerstate",
            Class::Denied,
        ),
        (
            Method::POST,
            PROFILER,
            "tm:ltm:rule-profiler:startstate",
            Class::Denied,
        ),
        (
            Method::GET,
            STATS,
            "tm:ltm:rule-profiler:rule-profilerstats",
            Class::Denied,
        ),
        (
            Method::GET,
            RULE_PATH,
            ":resterrorresponse",
            Class::Unrecognised,
        ),
    ] {
        let result = api.object(ObjectRequest {
            method,
            path,
            payload: None,
            kind,
            full_path: None,
            projected: false,
        });
        assert_eq!(result.unwrap_err().class(), Some(class));
    }
    assert!(script.0.borrow().is_empty());
}

#[test]
fn new_lab_responses_keep_fence_rejection_role_denial_and_profiler_contention_distinct() {
    use tcl_bigip_rest::api::{Class, Error as ApiError, Evidence, ObjectRequest};
    use tcl_bigip_rest::http::Method;

    const FENCE: &str = include_str!(
        "../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/FENCE-1-20261209T074515Z.txt"
    );
    const PROFILER: &str = include_str!(
        "../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PROF-2-lifecycle-20261209T075251Z.txt"
    );
    for (transcript, line, status, method, path, class) in [
        (
            FENCE,
            152,
            409,
            "PATCH",
            "/mgmt/tm/transaction/7",
            Class::Rejected,
        ),
        (
            FENCE,
            453,
            400,
            "PATCH",
            "/mgmt/tm/transaction/7",
            Class::Rejected,
        ),
        (
            FENCE,
            1082,
            400,
            "PATCH",
            "/mgmt/tm/transaction/7",
            Class::Denied,
        ),
        (
            PROFILER,
            407,
            400,
            "POST",
            "/mgmt/tm/ltm/rule-profiler",
            Class::Busy,
        ),
        (FENCE, 465, 404, "GET", RULE_PATH, Class::Unrecognised),
    ] {
        let raw = transcript.lines().nth(line - 1).unwrap();
        let body: Value = serde_json::from_str(raw).unwrap();
        let script = Script::new([answered(method, path, status, &body)]);
        let error = Api::new(&script)
            .object(ObjectRequest {
                method: Method::from_bytes(method.as_bytes()).unwrap(),
                path,
                payload: None,
                kind: "tm:example:state",
                full_path: None,
                projected: false,
            })
            .unwrap_err();
        let ApiError::Appliance(error) = error else {
            panic!("expected an answered appliance error");
        };
        assert_eq!(error.class, class);
        assert_eq!(Some(error.message.as_str()), body["message"].as_str());
        if class == Class::Unrecognised {
            assert_eq!(error.evidence, None);
            assert_eq!(error.mcpd.unwrap().code, "01020036");
        } else {
            assert!(matches!(
                error.evidence,
                Some(Evidence::Transcript { line: recorded, .. })
                    if usize::try_from(recorded).unwrap() == line
            ));
        }
        assert!(script.0.borrow().is_empty());
    }
}

#[test]
fn paging_re_pins_localhost_and_requires_a_complete_result() {
    const PATH: &str = "/mgmt/tm/ltm/rule";
    const KIND: &str = "tm:ltm:rule:rulecollectionstate";
    let script = Script::new([
        Step::json(
            "GET",
            PATH,
            &json!({"kind": KIND, "items": [{}], "startIndex": 1, "itemsPerPage": 1, "totalItems": 2, "nextLink": "https://localhost/mgmt/tm/ltm/rule?$skip=1&ver=21.1.0.1"}),
        ),
        Step::json(
            "GET",
            "/mgmt/tm/ltm/rule?$skip=1&ver=21.1.0.1",
            &json!({"kind": KIND, "items": [{}], "startIndex": 2, "itemsPerPage": 1, "totalItems": 2}),
        ),
        Step::json(
            "GET",
            PATH,
            &json!({"kind": KIND, "items": [{}], "startIndex": 1, "itemsPerPage": 1, "totalItems": 2, "nextLink": "https://another.invalid/mgmt/tm/ltm/rule?$skip=1"}),
        ),
        Step::json(
            "GET",
            PATH,
            &json!({"kind": KIND, "items": [{}], "startIndex": 1, "itemsPerPage": 1, "totalItems": 2, "nextLink": "https://localhost/mgmt/tm/ltm/virtual?$skip=1"}),
        ),
    ]);
    let api = Api::new(&script);
    assert_eq!(api.collection(PATH, KIND).unwrap().items.len(), 2);
    assert!(api.collection(PATH, KIND).is_err());
    assert!(api.collection(PATH, KIND).is_err());
    assert!(script.0.borrow().is_empty());
}

#[test]
fn refused_commit_discards_without_polling_and_keeps_the_denial() {
    let script = Script::new([
        current("old", 1, "\"before\""),
        current("old", 1, "\"before\""),
        tx("POST", TX, "STARTED").sending(json!({})),
        stage(),
        current("old", 1, "\"before\""),
        answered(
            "PATCH",
            TX_ID,
            401,
            &json!({"code": 401, "message": "privilege refused"}),
        )
        .sending(json!({"state": "VALIDATING"})),
        tx("DELETE", TX_ID, "ROLLED_BACK"),
    ]);
    let appliance = Appliance::new(Api::new(&script));
    let baseline = appliance.rule_source(RULE).unwrap();
    assert!(
        matches!(appliance.ensure_rule_source(&baseline, "new", &wait()),
        Err(Error::Rejected { reason, discard: None, .. }) if reason.contains("privilege refused"))
    );
    assert!(script.0.borrow().is_empty());
}

#[test]
fn failed_transaction_retains_failure_reason() {
    let script = Script::new([Step::json(
        "GET",
        TX_ID,
        &json!({"transId": 42, "state": "FAILED", "failureReason": "first command refused"}),
    )]);
    let transaction = Api::new(&script)
        .transaction_state(TransactionId(42))
        .unwrap();
    assert_eq!(
        transaction.failure_reason.as_deref(),
        Some("first command refused")
    );
}

mod estate_cases;

mod profile_cases;
