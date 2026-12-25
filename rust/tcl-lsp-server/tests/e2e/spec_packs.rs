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

//! `SpecTcl` spec packs, end to end (`docs/design/registry/spec-packs.md`).
//!
//! The claim under test is the whole point of the feature: **a user with a
//! private Tcl library drops a `.tclspec` in their workspace and their own
//! commands start behaving like shipped ones** — no Rust toolchain, no server
//! rebuild. So these tests drive the real binary over JSON-RPC against a real
//! directory, and assert on what the editor would show: hover text, the
//! absence of an unknown-command diagnostic, and load notices squiggled on the
//! pack file itself.

use crate::common::helpers::{decode_semantic_tokens, hover_text};
use crate::common::{Lsp, scaled_timeout};
use serde_json::{Value, json};
use std::path::Path;

#[path = "spec_packs/environment_lifecycle.rs"]
mod environment_lifecycle;

#[path = "spec_packs/bundled_packs.rs"]
mod bundled_packs;
#[path = "spec_packs/claimed_extensions.rs"]
mod claimed_extensions;
#[path = "spec_packs/hook_bodies.rs"]
mod hook_bodies;
#[path = "spec_packs/pack_commands.rs"]
mod pack_commands;
#[path = "spec_packs/pack_documents.rs"]
mod pack_documents;
#[path = "spec_packs/reload.rs"]
mod reload;

/// A pack declaring one command with enough detail to be recognisable in
/// hover: a summary, a synopsis, and a real arity.
const MYLIB_PACK: &str = r"
speclib mylib 1 {
    command mylib::with_var {
        arity 2..3
        arg 0 -role VarWrite
        arg 1 -role Body
        hover {
            summary  {Run a script with a caller variable bound.}
            synopsis {mylib::with_var varName script ?mode?}
            returns  {The script's result.}
        }
    }
}
";

/// A private on-disk workspace for one test.
///
/// The name is deliberately plain ASCII: these paths become `file://` URIs on
/// both sides of the protocol, and the server percent-encodes what
/// the canonical file URI owner specifies. A directory named after `ThreadId(17)` is
/// then two different strings depending on who built the URI, which is a
/// property of the test fixture and not of anything worth testing.
fn workspace(name: &str) -> crate::common::ScratchDir {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-spec-packs-{name}-{}-{unique}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("workspace root");
    // macOS exposes its temporary directory through `/var`, a symlink to
    // `/private/var`. Pack discovery canonicalises paths before publishing
    // diagnostics, so keep the client-side fixture URI in that same spelling.
    crate::common::ScratchDir::at(std::fs::canonicalize(root).expect("canonical workspace root"))
}

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent dir");
    }
    std::fs::write(path, body).expect("write");
}

fn file_uri(path: &Path) -> String {
    tcl_lsp_server::canonical_file_uri(path)
        .expect("pack fixture path has a representable file URI")
        .to_string()
}

/// Tell the server a pack file moved, exactly as a client's file watcher would.
fn notify_pack_changed(lsp: &mut Lsp, path: &Path, kind: i64) {
    lsp.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": file_uri(path), "type": kind }] }),
    );
}

const CREATED: i64 = 1;
const CHANGED: i64 = 2;
const DELETED: i64 = 3;

/// The packs the server reports as loaded, from `tcl-lsp.getEffectiveConfig`.
///
/// The settle signal these tests wait on. W123 is deliberately *not* it: the
/// analyser skips the unknown-command check for any name containing `::`
/// ("qualified — defer to per-namespace logic, conservative skip"), so a
/// namespaced pack command never had a W123 to suppress in the first place.
/// What a pack demonstrably changes for a qualified name is what the server
/// *knows* about it — hover, signature, arity — so that is what is asserted,
/// with this as the barrier.
fn loaded_packs(lsp: &mut Lsp) -> Vec<Value> {
    lsp.effective_config("")
        .get("spec_packs_loaded")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The names of every pack the server reports as loaded.
///
/// A workspace pack is not the only thing in the list: the server also
/// discovers the **bundled** tier (the loadables tcl-lsp ships), so a test
/// about *this* workspace's pack must name it rather than count.
fn pack_names(lsp: &mut Lsp) -> Vec<String> {
    loaded_packs(lsp)
        .iter()
        .filter_map(|pack| pack.get("name").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect()
}

/// Block until the server reports a loaded pack called `name` — the settle
/// barrier for a workspace pack, since the bundled tier makes "any pack at
/// all" true from the first reload.
fn await_pack_named(lsp: &mut Lsp, name: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !pack_names(lsp).iter().any(|loaded| loaded == name) {
        assert!(
            std::time::Instant::now() < deadline,
            "the `{name}` pack was never reported as loaded; got {:?}",
            pack_names(lsp)
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// A document already open when its pack's environment goes live follows it.
///
/// A document's dialect is resolved when it opens. An editor restoring its
/// tabs sends `didOpen` before the startup reload has loaded the workspace
/// pack, so those documents are routed without the pack's environment. The
/// reload that publishes it has to route them again; otherwise they keep the
/// session dialect — the wrong command set, the wrong diagnostics — until the
/// user happens to edit or reopen each one (#2181).
///
/// Opened here before the pack exists, then the pack is created: the same
/// reload path as the startup one, without racing it.
#[test]
fn a_document_open_before_its_pack_environment_loads_follows_it() {
    const NINE_PACK: &str = r"
speclib ninelib 1.0 {
    environment nine-shell-tcl {
        display_name   {Nine Shell}
        core           tcl 9.0
        file_extension nsh -name {Nine Shell Script}
    }
}
";
    let root = workspace("environment-before-open");
    let source = "set n [lseq 3]\nputs $n\n";
    let early = root.join("early.nsh");
    let plain = root.join("plain.tcl");
    write(&early, source);
    write(&plain, source);

    let mut lsp = Lsp::with_config_at_root(json!({}), &root);
    let dialect = |lsp: &mut Lsp, uri: &str| -> String {
        lsp.effective_config(uri)
            .get("dialect")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let disabled_lseq = |diags: &[Value]| {
        diags
            .iter()
            .any(|diag| diag.get("code").and_then(Value::as_str) == Some("W002"))
    };

    let early_uri = file_uri(&early);
    let plain_uri = file_uri(&plain);
    lsp.open_ready(&early_uri, source);
    lsp.open_ready(&plain_uri, source);
    let session = dialect(&mut lsp, &plain_uri);
    assert_eq!(
        dialect(&mut lsp, &early_uri),
        session,
        "premise: with no pack, the extension routes nowhere special"
    );

    let pack = root.join(".tcl-lsp/ninelib.tclspec");
    write(&pack, NINE_PACK);
    notify_pack_changed(&mut lsp, &pack, CREATED);
    await_pack_named(&mut lsp, "ninelib");
    let deadline = std::time::Instant::now() + scaled_timeout(std::time::Duration::from_secs(30));
    while dialect(&mut lsp, &early_uri) != "nine-shell-tcl" {
        assert!(
            std::time::Instant::now() < deadline,
            "a document open before its pack loaded stayed on {:?}",
            dialect(&mut lsp, &early_uri)
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let early_diags = lsp.pull_diagnostics(&early_uri);
    assert!(
        !disabled_lseq(&early_diags),
        "the re-routed document is analysed as Tcl 9.0: {early_diags:#?}"
    );

    // The control: a plain `.tcl` buffer keeps the session dialect, and with
    // it the diagnostic the environment lifts.
    assert_eq!(dialect(&mut lsp, &plain_uri), session);
    let plain_diags = lsp.pull_diagnostics(&plain_uri);
    assert!(
        disabled_lseq(&plain_diags),
        "the session dialect still disables lseq: {plain_diags:#?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}
