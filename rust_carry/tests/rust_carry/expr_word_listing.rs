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

//! A braced `[expr {…}]` word compiles inline wherever tclsh compiles it
//! (#2490): `tcl dis` against `tcl::unsupported::disassemble proc` listings
//! captured from tclsh 8.5.19, 8.6.18, 9.0.5 and 9.1.0 by
//! `fixtures/expr_word/capture.tcl`.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/expr_word")
}

/// Each procedure's `(pc) mnemonic operands` lines, comments dropped, from a
/// `tcl dis` listing (`ByteCode ::NAME`) or a capture (`proc NAME`).
fn procedure_instructions(listing: &str) -> BTreeMap<String, Vec<String>> {
    let mut bodies = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in listing.lines() {
        let header = line
            .strip_prefix("proc ")
            .or_else(|| line.strip_prefix("ByteCode ::"))
            .map(|rest| rest.split(',').next().unwrap_or(rest));
        if let Some(name) = header {
            bodies.insert(name.to_owned(), Vec::new());
            current = Some(name.to_owned());
        } else if let Some(text) = line.trim_start().strip_prefix('(')
            && let Some(body) = current.as_ref().and_then(|name| bodies.get_mut(name))
        {
            let text = text.split('#').next().unwrap_or(text).trim_end();
            body.push(format!("({text}"));
        }
    }
    bodies.remove("top");
    bodies
}

fn dis(release: &str) -> String {
    let bodies = fixtures().join("bodies.tcl");
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args([
            "dis",
            "--dialect",
            &format!("tcl{release}"),
            bodies.to_str().expect("utf-8 path"),
        ])
        .output()
        .expect("spawn tcl");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8")
}

#[test]
fn dis_compiles_a_braced_expr_word_inline_as_tclsh_does() {
    for release in ["8.5", "8.6", "9.0", "9.1"] {
        let captured = std::fs::read_to_string(fixtures().join(format!("tclsh{release}.txt")))
            .expect("captured listing");
        let tclsh = procedure_instructions(&captured);
        let ours = procedure_instructions(&dis(release));
        for (name, expected) in &tclsh {
            assert_eq!(
                ours.get(name),
                Some(expected),
                "{name} under tcl dis --dialect tcl{release} against tclsh {release}"
            );
        }
    }
}
