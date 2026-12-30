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

//! One quotation mark alone in an iRule must not hide the objects after it.
//! BIG-IP counts only the braces of a rule.
//!
//! Each command reads a configuration with the marks, and the same one with a
//! letter in their place. The results must agree.

use std::io::Write as _;
use std::process::{Command, Stdio};

const POOL: &str = "ltm pool /Common/NAME { }\n";
const SECRET: &str = "auth user shop {\n    encrypted-password hidden-value\n}\n";
const VIRTUAL: &str = "ltm virtual /Common/v {\n    destination /Common/192.0.2.1:80\n    \
                       pool /Common/p1\n    rules { /Common/a }\n}\n";

fn rule(name: &str) -> String {
    format!(
        "ltm rule /Common/{name} {{\nwhen HTTP_REQUEST {{\n    # a \" here\n    pool /Common/p1\n}}\n}}\n"
    )
}

fn pool(name: &str) -> String {
    POOL.replace("NAME", name)
}

/// Each layout, with the pools that it has.
fn layouts() -> [(&'static str, String, &'static [&'static str]); 3] {
    [
        (
            "one rule",
            [&rule("a"), &pool("p1"), VIRTUAL, SECRET, &pool("p2")].concat(),
            &["p1", "p2"],
        ),
        (
            "two rules",
            [
                &rule("a"),
                &pool("p1"),
                VIRTUAL,
                SECRET,
                &rule("b"),
                &pool("p2"),
                SECRET,
            ]
            .concat(),
            &["p1", "p2"],
        ),
        (
            "the last rule",
            [&pool("p1"), VIRTUAL, SECRET, &rule("a"), &pool("p2")].concat(),
            &["p1", "p2"],
        ),
    ]
}

fn run(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_f5-query"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn f5-query binary");
    let mut stdin = child.stdin.take().expect("piped stdin");
    stdin.write_all(input.as_bytes()).expect("write stdin");
    drop(stdin);
    let output = child.wait_with_output().expect("wait for f5-query");
    let text = String::from_utf8(output.stdout).expect("UTF-8 output");
    assert!(
        !text.is_empty(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

fn without_marks(text: &str) -> String {
    text.replace('"', "x")
}

#[test]
fn query_lists_each_object() {
    for (layout, text, pools) in layouts() {
        let found = run(&["query", "--raw", ".ltm.pool[].name", "-"], &text);
        assert_eq!(found.lines().collect::<Vec<_>>(), pools, "{layout}");
        let found = run(&["query", "--raw", ".ltm.virtual[].name", "-"], &text);
        assert_eq!(found.trim(), "v", "{layout}");
    }
}

#[test]
fn validate_has_the_findings_of_each_object() {
    for (layout, text, pools) in layouts() {
        let found = run(&["validate", "-"], &text);
        for pool in pools {
            assert!(
                found.contains(&format!("empty-pool: /Common/{pool}:")),
                "{layout}: {found}"
            );
        }
        assert_eq!(
            found,
            run(&["validate", "-"], &without_marks(&text)),
            "{layout}"
        );
    }
}

#[test]
fn redact_hides_each_secret() {
    for (layout, text, _) in layouts() {
        let found = run(&["redact", "-"], &text);
        assert!(!found.contains("hidden-value"), "{layout}: {found}");
        assert_eq!(
            found.matches("<REDACTED>").count(),
            text.matches("hidden-value").count(),
            "{layout}"
        );
        assert_eq!(
            without_marks(&found),
            run(&["redact", "-"], &without_marks(&text)),
            "{layout}"
        );
    }
}

/// BIG-IP refuses this rule. A check of the file must still see the rest.
#[test]
fn a_brace_between_marks_hides_no_object() {
    let rule = "ltm rule /Common/a {\n    set x \"a}b\"\n    if { 1 } { }\n}\n";
    let text = [rule, &pool("p1"), SECRET, &pool("p2")].concat();
    let found = run(&["query", "--raw", ".ltm.pool[].name", "-"], &text);
    assert_eq!(found.lines().collect::<Vec<_>>(), ["p1", "p2"]);
    let found = run(&["validate", "-"], &text);
    assert_eq!(found.matches("empty-pool:").count(), 2, "{found}");
    let found = run(&["redact", "-"], &text);
    assert!(!found.contains("hidden-value"), "{found}");
}
