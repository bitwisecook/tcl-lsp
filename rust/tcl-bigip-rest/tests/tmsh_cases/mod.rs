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

use serde_json::json;
use tcl_bigip_rest::{
    api::{Api, Class},
    lifecycle::{Kind, ObjectId, Observation},
    managed::{ReadDriver, ReadError, TmshDriver, TmshList, TmshTransport},
};

use super::{Script, Step, answered};

const TRANSCRIPT: &str = include_str!(
    "../../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-4-field-getters-20261208T101755Z.txt"
);
const PATH: &str = "/Common/__tcl_lsp_probe_fu21_s4f_vs";
const COMMAND: &str = "tmsh list ltm virtual /Common/__tcl_lsp_probe_fu21_s4f_vs";
const BASH: &str = "/mgmt/tm/util/bash";

fn list_output() -> String {
    let start = "  ltm virtual __tcl_lsp_probe_fu21_s4f_vs {";
    let (_, body) = TRANSCRIPT.split_once(start).expect("captured virtual");
    let (body, _) = body
        .split_once("\n  ltm pool ")
        .expect("next captured stanza");
    format!("{start}{body}")
}

fn id() -> ObjectId {
    ObjectId {
        authority: "east".into(),
        partition: "Common".into(),
        kind: Kind::Virtual,
        name: PATH.into(),
    }
}

struct FixtureSsh(&'static str, String);

impl TmshTransport for FixtureSsh {
    fn list(&self, request: &TmshList<'_>) -> Result<String, ReadError> {
        assert_eq!(request.shell_command(), self.0);
        Ok(self.1.clone())
    }
}

fn request() -> serde_json::Value {
    json!({"command":"run","utilCmdArgs":format!(
        "-c \"if {COMMAND} 2>&1; then printf '\\n__tcl_lsp_tmsh_status=ok\\n'; else printf '\\n__tcl_lsp_tmsh_status=failed\\n'; fi\""
    )})
}

fn rest_output(output: &str) -> Step {
    Step::json(
        "POST",
        BASH,
        &json!({
            "kind": "tm:util:bash:runstate",
            "command": "run",
            "commandResult": output,
        }),
    )
    .sending(request())
}

#[test]
fn ssh_and_rest_carriers_return_the_same_managed_projection() {
    let output = list_output();
    let ssh = TmshDriver::new("writer".into(), FixtureSsh(COMMAND, output.clone()));
    let script = Script::new([rest_output(&format!(
        "{output}\n__tcl_lsp_tmsh_status=ok\n"
    ))]);
    let rest = TmshDriver::new("writer".into(), Api::new(&script));
    let fields = json!({"destination":null,"rule_paths":null});
    let expected = ssh.observe("writer", &id(), &fields).unwrap();
    assert_eq!(rest.observe("writer", &id(), &fields).unwrap(), expected);
    assert!(
        matches!(expected, Observation::Present { value, owner: None, restorable: false, .. }
        if value["destination"] == "192.168.9.24:19954"
        && value["rule_paths"].as_array().unwrap().len() == 1)
    );
    assert_eq!(script.0.borrow().len(), 0);
}

#[test]
fn rest_transport_requires_command_success_and_preserves_api_denials() {
    let output = list_output();
    let script = Script::new([
        rest_output(&output),
        rest_output(&format!("{output}\n__tcl_lsp_tmsh_status=failed\n")),
        answered(
            "POST",
            BASH,
            400,
            &json!({
                "code": 400, "message": "\"bash\" unexpected argument", "apiError": 26_214_401
            }),
        )
        .sending(request()),
    ]);
    let driver = TmshDriver::new("writer".into(), Api::new(&script));
    let fields = json!({"destination":null});
    for (class, diagnostic) in [
        (Class::Unrecognised, "exit status is missing"),
        (Class::Unrecognised, "tmsh list failed"),
        (Class::Denied, "unexpected argument"),
    ] {
        let error = driver.observe("writer", &id(), &fields).unwrap_err();
        assert_eq!(error.class(), Some(class));
        assert!(error.to_string().contains(diagnostic));
    }
    assert_eq!(script.0.borrow().len(), 0);
}

#[test]
fn tmsh_driver_blocks_invalid_paths_and_distrusts_partial_output() {
    let fields = json!({"destination":null});
    let mock = Script::new([]);
    let driver = TmshDriver::new("writer".into(), Api::new(&mock));
    let forged = ObjectId {
        name: format!("{PATH}; invalid"),
        ..id()
    };
    assert_eq!(
        driver.observe("writer", &forged, &fields).unwrap(),
        Observation::Unknown
    );
    assert!(driver.observe("peer", &id(), &fields).is_err());

    let output = list_output();
    for body in [
        output.trim_end().trim_end_matches('}').to_owned(),
        format!("{output}\nother object {{ }}"),
        output.replace("__tcl_lsp_probe_fu21_s4f_vs", "another-virtual"),
    ] {
        let driver = TmshDriver::new("writer".into(), FixtureSsh(COMMAND, body));
        assert!(driver.observe("writer", &id(), &fields).is_err());
    }
}

#[test]
fn tmsh_pool_uses_the_shared_structured_monitor_policy() {
    let object = ObjectId {
        kind: Kind::Pool,
        name: "/Common/App/web".into(),
        ..id()
    };
    let driver = TmshDriver::new(
        "writer".into(),
        FixtureSsh(
            "tmsh list ltm pool /Common/App/web",
            "ltm pool /Common/App/web {
    monitor min 1 of { /Common/tcp /Common/App/https }
}
"
            .into(),
        ),
    );
    let policy = driver
        .observe("writer", &object, &json!({"monitor_policy":null}))
        .unwrap();
    assert!(matches!(policy, Observation::Present { value, .. }
    if value["monitor_policy"] == json!({
        "mode":"at_least", "minimum":1,"monitors":["/Common/tcp","/Common/App/https"]
    })));
}
