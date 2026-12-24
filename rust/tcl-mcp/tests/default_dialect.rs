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

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

// #2685: a session that names no dialect runs as tcl8.6. #2721: diagnostic
// tools advertise and return structured results. #2722: the guidance is a
// readable resource.
#[test]
fn fresh_mcp_session_uses_tcl86() {
    let source = "set items {a b}\nlmap item $items {string toupper $item}\nlpop items\n";
    let mut server = Command::new(env!("CARGO_BIN_EXE_tcl-mcp"))
        .current_dir(env!("CARGO_TARGET_TMPDIR"))
        .env("XDG_CACHE_HOME", env!("CARGO_TARGET_TMPDIR"))
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("APPDATA")
        .env_remove("HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start tcl-mcp");
    let mut input = server.stdin.take().expect("MCP stdin");
    let mut output = BufReader::new(server.stdout.take().expect("MCP stdout"));

    let mut send = |method: &str, id: Option<u32>, params: Value| {
        let mut request = json!({"jsonrpc": "2.0", "method": method, "params": params});
        if let Some(id) = id {
            request["id"] = json!(id);
        }
        writeln!(input, "{request}").expect("write MCP request");
        id.map(|id| {
            let mut line = String::new();
            output.read_line(&mut line).expect("read MCP response");
            let reply: Value = serde_json::from_str(&line).expect("MCP response JSON");
            assert_eq!(reply["id"], id, "{reply}");
            assert!(reply.get("error").is_none(), "{reply}");
            reply
        })
    };

    send(
        "initialize",
        Some(1),
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "default-dialect-test", "version": "1"}
        }),
    );
    send("notifications/initialized", None, json!({}));
    let catalogue = send("tools/list", Some(4), json!({})).unwrap();
    for name in ["analyze", "validate", "review", "find-legacy"] {
        let tool = catalogue["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .expect("diagnostic tool advertised");
        assert_eq!(tool["outputSchema"]["type"], "object");
        assert_eq!(
            tool["outputSchema"]["$defs"]["diagnostic"]["properties"]["range"]["$ref"],
            "#/$defs/Range"
        );
    }
    let resource_uri = "skill://tcl-analysis/SKILL.md";
    let resources = send("resources/list", Some(5), json!({})).unwrap();
    assert_eq!(resources["result"]["resources"][0]["uri"], resource_uri);
    let resource = send("resources/read", Some(6), json!({"uri": resource_uri})).unwrap();
    let guide = resource["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(guide.contains("name: tcl-analysis"), "{resource}");

    let mut call_tool = |id, name, arguments| {
        let reply = send(
            "tools/call",
            Some(id),
            json!({"name": name, "arguments": arguments}),
        )
        .expect("tool response");
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("tool response text");
        let result = serde_json::from_str::<Value>(text).expect("tool result JSON");
        if name == "analyze" {
            assert_eq!(reply["result"]["structuredContent"], result);
        }
        result
    };

    let result = call_tool(2, "analyze", json!({"source": source}));
    let session = call_tool(3, "set_dialect", json!({"dialect": "tcl8.6"}));
    drop(input);
    assert!(server.wait().expect("stop tcl-mcp").success());

    assert_eq!(session["previous"], "tcl8.6", "{session}");
    // Tcl 8.6 supports lmap, and lpop first appeared in Tcl 9.0.
    let unavailable: Vec<_> = result["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|diagnostic| diagnostic["code"] == "W002")
        .collect();
    assert_eq!(unavailable.len(), 1, "{result}");
    assert!(
        unavailable[0]["message"].as_str().unwrap().contains("lpop"),
        "{result}"
    );
}
