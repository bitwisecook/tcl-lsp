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

//! `initializationOptions.viewOnlySchemes`: an open Git revision is a view of
//! code outside the workspace and must not feed the workspace's own analysis.
//!
//! ```text
//! # git:/…/lib.tcl?HEAD~1   (old revision, open in a diff)
//! proc helper {args} {}
//! # lib.tcl                  (working tree)
//! proc helper {x} {}
//! # caller.tcl
//! helper a b
//! ```
//!
//! Oracle — C Tcl 9.0.4, sourcing the working tree only:
//!
//! ```text
//! % proc helper {x} {} ; helper a b
//! wrong # args: should be "helper x"
//! ```

use crate::common::{Lsp, unique_uri};
use serde_json::{Value, json};
use std::time::Duration;

const OLD_LIB: &str = "proc helper {args} {}\n";
const LIB: &str = "proc helper {x} {}\n";
const CALLER: &str = "helper a b\n";

fn has(diags: &[Value], code: &str) -> bool {
    diags
        .iter()
        .any(|d| d.get("code").and_then(Value::as_str) == Some(code))
}

/// A server whose client lists `schemes` as view-only, as the VS Code client
/// does from `tclLsp.viewOnlySchemes`.
fn server(schemes: &[&str]) -> Lsp {
    let mut lsp = Lsp::spawn(json!({ "features": { "linkedEditingRange": true } }));
    let root = format!("file:///e2e/root-{}", std::process::id());
    lsp.request(
        "initialize",
        json!({
            "processId": std::process::id(),
            "rootUri": root,
            "workspaceFolders": [{ "uri": root, "name": "e2e" }],
            "capabilities": {},
            "clientInfo": { "name": "tcl-lsp-e2e", "version": "1.0" },
            "initializationOptions": { "viewOnlySchemes": schemes },
        }),
    );
    lsp.notify("initialized", json!({}));
    lsp
}

/// Open the three documents, the old revision first, and return the caller's
/// URI and the revision's. A listed revision publishes the excluded marker
/// rather than an index update, so it gets that barrier instead.
fn open_fixture(lsp: &mut Lsp, view_only: bool) -> (String, String) {
    let lib = unique_uri("tcl");
    let revision = format!("{}?HEAD~1", lib.replacen("file://", "git:", 1));
    if view_only {
        lsp.open_document(&revision, OLD_LIB);
        let diags = lsp.await_diagnostics_excluded(&revision, Duration::from_secs(20), 0);
        assert!(
            diags.is_empty(),
            "the revision gets no diagnostics: {diags:?}"
        );
    } else {
        lsp.open_ready(&revision, OLD_LIB);
    }
    lsp.open_ready(&lib, LIB);
    let caller = unique_uri("tcl");
    lsp.open_ready(&caller, CALLER);
    (caller, revision)
}

/// With `git` listed, the revision's `{args}` signature does not excuse the
/// working-tree call, workspace symbols do not list the revision, and the
/// revision itself gets highlighting but no diagnostics.
#[test]
fn an_open_revision_does_not_change_workspace_diagnostics() {
    let mut lsp = server(&["Git"]);
    let (caller, revision) = open_fixture(&mut lsp, true);

    let pushed =
        lsp.await_diagnostics_settled(&caller, Duration::from_secs(20), |d| has(d, "E003"));
    assert!(has(&pushed, "E003"), "push: {pushed:?}");
    let pulled = lsp.pull_diagnostics(&caller);
    assert!(
        has(&pulled, "E003"),
        "pull must agree with push: {pulled:?}"
    );

    let symbols = lsp.workspace_symbols("helper").to_string();
    assert!(
        !symbols.contains("git:"),
        "workspace symbols must not list the revision: {symbols}",
    );

    // The pull channel agrees that the view has no diagnostics of its own.
    assert_eq!(lsp.pull_diagnostics(&revision), Vec::<Value>::new());

    // The view keeps its own providers.
    let tokens = lsp.semantic_tokens_settled(&revision);
    assert!(
        tokens["data"]
            .as_array()
            .is_some_and(|data| !data.is_empty()),
        "the revision still gets semantic tokens: {tokens}",
    );
}

/// Control: without the scheme listed, the revision is an ordinary open
/// document and its `{args}` proc widens the arity union, so the fixture does
/// exercise the cross-file path the test above guards.
#[test]
fn an_unlisted_revision_still_joins_the_workspace() {
    let mut lsp = server(&[]);
    let (caller, _) = open_fixture(&mut lsp, false);
    let pulled = lsp.pull_diagnostics(&caller);
    assert!(!has(&pulled, "E003"), "{pulled:?}");
}
