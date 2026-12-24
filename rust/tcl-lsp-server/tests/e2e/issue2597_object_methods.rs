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

//! Issue #2597 over the wire — per-object methods installed by
//! `oo::objdefine` have references, a clickable code lens, rename and
//! document symbols.  The rename output is executed under tclsh when one is
//! available.

use serde_json::Value;

use crate::common::helpers::{rename_edits, start_lines, symbol_names};
use crate::common::{Lsp, unique_uri};

const SRC: &str = "oo::class create C {}\nC create one\nC create two\noo::objdefine one {\n    method ping {} { return pong }\n    method go {} { return [my ping] }\n}\nputs [one ping]\nputs [one go]\nputs [catch {two ping}]\n";

fn apply(src: &str, edits: &[Value]) -> String {
    let mut lines: Vec<String> = src.split('\n').map(str::to_owned).collect();
    let mut sorted: Vec<&Value> = edits.iter().collect();
    let key = |e: &Value| {
        (
            e["range"]["start"]["line"].as_u64().unwrap(),
            e["range"]["start"]["character"].as_u64().unwrap(),
        )
    };
    sorted.sort_by_key(|e| std::cmp::Reverse(key(e)));
    for e in sorted {
        let (l, c) = key(e);
        let end = usize::try_from(e["range"]["end"]["character"].as_u64().unwrap()).unwrap();
        lines[usize::try_from(l).unwrap()].replace_range(
            usize::try_from(c).unwrap()..end,
            e["newText"].as_str().unwrap(),
        );
    }
    lines.join("\n")
}

fn tclsh(version: &str, script: &str) -> Option<String> {
    use std::io::Write;
    let exe = std::path::PathBuf::from(format!("/root/.local/bin/tclsh{version}"));
    if !exe.exists() {
        return None;
    }
    let mut child = std::process::Command::new(exe)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.as_mut()?.write_all(script.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    assert!(
        out.status.success(),
        "{script}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[test]
fn per_object_method_references_lens_rename_and_symbols_2597() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, SRC);

    // Find References from the declaration: itself, the `my` call, the call
    // on `one` — never `two`'s.
    let refs = lsp.references(&uri, 4, 12, true);
    assert_eq!(
        start_lines(&refs).into_iter().collect::<Vec<_>>(),
        vec![4, 5, 7]
    );

    // The lens on the declaration resolves to a clickable, correct count.
    let lenses = lsp.code_lens(&uri);
    let lens = lenses
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["range"]["start"]["line"].as_i64() == Some(4))
        .expect("lens on `method ping`")
        .clone();
    let resolved = lsp.code_lens_resolve(lens);
    assert_eq!(resolved["command"]["title"], "2 references");
    assert_eq!(resolved["command"]["command"], "tcl-lsp.showReferences");

    // The outline lists the object and both methods.
    let symbols = lsp.document_symbols(&uri);
    let names = symbol_names(&symbols);
    for want in ["one", "ping", "go"] {
        assert!(names.contains(want), "{want} missing from {names:?}");
    }

    // Rename from the call site, then run the result.
    let result = lsp.rename(&uri, 7, 10, "pang");
    let edits = rename_edits(&result).get(&uri).cloned().unwrap_or_default();
    assert_eq!(edits.len(), 3, "{edits:?}");
    let renamed = apply(SRC, &edits);
    assert!(
        renamed.contains("method pang") && renamed.contains("[my pang]"),
        "{renamed}"
    );
    assert!(renamed.contains("[one pang]"), "{renamed}");
    assert!(renamed.contains("{two ping}"), "{renamed}");
    for version in ["8.6", "9.0"] {
        let before = tclsh(version, SRC);
        let after = tclsh(version, &renamed);
        assert_eq!(before, after, "behaviour unchanged under tclsh {version}");
    }
}

/// PR #2683 review: the object's own `filter` and `deletemethod` words name
/// the per-object method.  References and the lens count them, and the
/// rename rewrites them — left behind, the filter stops firing and the
/// `deletemethod` errors `method trace does not exist` (tclsh 8.6 / 9.0).
const FILTERED: &str = "oo::object create solo\noo::objdefine solo { method trace {} {puts TRACE; next}; method hi {} {puts hi}; filter trace }\nsolo hi\noo::objdefine solo deletemethod trace\nsolo hi\n";

#[test]
fn per_object_filter_and_deletemethod_words_rename_with_the_method_2683() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, FILTERED);

    let refs = lsp.references(&uri, 1, 29, false);
    assert_eq!(
        start_lines(&refs).into_iter().collect::<Vec<_>>(),
        vec![1, 3],
        "{refs:?}"
    );
    assert_eq!(refs.as_array().map_or(0, Vec::len), 2, "{refs:?}");

    let result = lsp.rename(&uri, 1, 29, "tr");
    let edits = rename_edits(&result).get(&uri).cloned().unwrap_or_default();
    assert_eq!(edits.len(), 3, "{edits:?}");
    let renamed = apply(FILTERED, &edits);
    assert!(
        renamed.contains("method tr {}")
            && renamed.contains("filter tr }")
            && renamed.contains("deletemethod tr\n"),
        "{renamed}"
    );
    for version in ["8.6", "9.0"] {
        let before = tclsh(version, FILTERED);
        let after = tclsh(version, &renamed);
        assert_eq!(before, after, "behaviour unchanged under tclsh {version}");
    }
}
