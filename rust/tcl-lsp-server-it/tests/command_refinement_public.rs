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

#![recursion_limit = "256"]

use tcl_lsp_server_it::readonly_reports_support as support;

use serde_json::{Value, json};
use support::Session;

#[tokio::test]
async fn cross_file_arity_is_reported_when_unknown_command_is_disabled() {
    let mut session = Session::start().await;
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {
                "dialect": "tcl", "features": {"crossFileResolution": true},
                "diagnostics": {"W123": false}
            }}}),
        )
        .await;
    let config = session
        .request(
            "workspace/executeCommand",
            json!({"command":"tcl-lsp.getEffectiveConfig", "arguments":[""]}),
        )
        .await;
    assert!(config.get("error").is_none(), "{config}");
    let provider = "file:///refinement-public-lib.tcl";
    let caller = "file:///refinement-public-caller.tcl";
    session
        .open(provider, "proc helper {x y} { return $x }\n", "tcl")
        .await;
    session.open(caller, "helper a b c\n", "tcl").await;
    let response = session
        .request(
            "textDocument/diagnostic",
            json!({"textDocument":{"uri":caller}}),
        )
        .await;
    let items = response["result"]["items"]
        .as_array()
        .expect("full diagnostics report");
    let has = |code: &str| items.iter().any(|item: &Value| item["code"] == code);
    assert!(has("E003"), "{response}");
    assert!(!has("W123"), "{response}");
    session.stop().await;
}

/// Turn cross-file resolution on or off and wait until the server reports it.
async fn set_cross_file_resolution(session: &mut Session, enabled: bool) {
    session
        .notify(
            "workspace/didChangeConfiguration",
            json!({"settings": {"tclLsp": {
                "dialect": "tcl8.6", "features": {"crossFileResolution": enabled}
            }}}),
        )
        .await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let config = session
            .request(
                "workspace/executeCommand",
                json!({"command":"tcl-lsp.getEffectiveConfig", "arguments":[""]}),
            )
            .await;
        if config["result"]["dialect"] == "tcl8.6"
            && config["result"]["features"]["crossFileResolution"] == enabled
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "native configuration did not settle: {config}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Wait until `name` is indexed with a symbol in `provider`.
async fn await_workspace_symbol(session: &mut Session, name: &str, provider: &str) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let symbols = session
            .request("workspace/symbol", json!({"query":name}))
            .await;
        if symbols["result"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["location"]["uri"] == provider))
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "provider not indexed: {symbols}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn native_workspace_calls_settle_by_their_exact_name_only() {
    for enabled in [false, true] {
        let mut session = Session::start().await;
        set_cross_file_resolution(&mut session, enabled).await;
        session
            .open(
                "file:///refinement-native-decoy.tcl",
                "namespace eval decoy { proc helper {x y args} { return $x } }\n",
                "tcl",
            )
            .await;
        session
            .open(
                "file:///refinement-native-exact-provider.tcl",
                "proc exact_helper {x y args} { return $x }\n",
                "tcl",
            )
            .await;
        session
            .open(
                "file:///refinement-native-math-provider.tcl",
                "namespace eval ::tcl::mathfunc { proc Pi {} { return 3.14 } }\n",
                "tcl",
            )
            .await;
        for (name, provider) in [
            ("helper", "file:///refinement-native-decoy.tcl"),
            (
                "exact_helper",
                "file:///refinement-native-exact-provider.tcl",
            ),
        ] {
            await_workspace_symbol(&mut session, name, provider).await;
        }
        for (uri, source, name) in [
            (
                "file:///refinement-native-helper.tcl",
                "helper foo bar\n",
                "helper",
            ),
            (
                "file:///refinement-native-exact.tcl",
                "exact_helper foo bar\n",
                "exact_helper",
            ),
            (
                "file:///refinement-native-unknown.tcl",
                "neverDefinedAnywhereAtAll x\n",
                "neverDefinedAnywhereAtAll",
            ),
            ("file:///refinement-native-math.tcl", "expr {Pi()}\n", "Pi"),
        ] {
            session.open(uri, source, "tcl").await;
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
            let report = loop {
                let reply = session
                    .request(
                        "textDocument/diagnostic",
                        json!({"textDocument":{"uri":uri}}),
                    )
                    .await;
                if reply["error"]["code"] != -32801 {
                    break reply;
                }
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "content modified did not settle: uri={uri} name={name} crossFileResolution={enabled}: {reply}"
                );
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            };
            let items = report["result"]["items"]
                .as_array()
                .unwrap_or_else(|| panic!("expected full diagnostics: uri={uri} name={name} crossFileResolution={enabled}: {report}"));
            // Only `exact_helper` names a command that another open file declares.
            assert_eq!(
                items
                    .iter()
                    .any(|d| d["code"] == "W123" && d["data"]["subject"]["reportingName"] == name),
                name != "exact_helper",
                "crossFileResolution={enabled} name={name}: {report}"
            );
        }
        session.stop().await;
    }
}
