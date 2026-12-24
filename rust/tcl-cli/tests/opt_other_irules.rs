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

//! `tcl opt` on an iRule whose variables and procs other iRules of the same
//! virtual server can use (#3453).

use std::path::{Path, PathBuf};
use std::process::Command;

fn opt(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["opt", "--dialect", "f5-irules"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run tcl opt");
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("UTF-8 output");
    text.split("\n\n# ----")
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// A directory of `files` for one test.
fn files(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("other-irules-{test}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create the directory");
        std::fs::write(path, text).expect("write the file");
    }
    dir
}

const WRITER: &str = "when HTTP_REQUEST {\n    set mode a\n}\n";
const READER: &str = "when HTTP_RESPONSE {\n    log local0. $mode\n}\n";
const EMPTY: &str = "when HTTP_REQUEST {\n}\n";
const NOTE: &str = "may be unused, but this can't be determined without access to all iRules";

#[test]
fn an_unread_variable_stays_with_one_comment() {
    let dir = files("comment", &[("w.irul", WRITER), ("r.irul", READER)]);
    let kept = format!("when HTTP_REQUEST {{\n    # O126: 'mode' {NOTE}\n    set mode a\n}}\n");
    let text = opt(&dir, &["w.irul"]);
    assert_eq!(text.trim_end(), kept.trim_end());
    std::fs::write(dir.join("again.irul"), &kept).expect("write the file");
    for profile in ["full", "aggressive"] {
        let again = opt(&dir, &["again.irul", "--profile", profile]);
        assert_eq!(again.trim_end(), kept.trim_end());
    }
    // Two inputs are not a claim that there is no third iRule.
    assert!(opt(&dir, &["w.irul", "r.irul"]).contains("set mode a"));
}

#[test]
fn a_full_list_removes_only_what_no_irule_reads() {
    let conf = |rules: &[(&str, &str)]| {
        let stanza =
            |(name, body): &(&str, &str)| format!("ltm rule /Common/{name} {{\n{body}}}\n");
        rules.iter().map(stanza).collect::<String>()
    };
    let computed = "when HTTP_RESPONSE {\n    set n [HTTP::status]\n    log local0. [set $n]\n}\n";
    let dir = files(
        "list",
        &[
            ("w.irul", WRITER),
            ("r.irul", READER),
            ("computed.irul", computed),
            ("rules/r.irul", READER),
            ("lists/both.txt", "# every iRule\n../w.irul\n\n../r.irul\n"),
            ("lists/one.txt", "../w.irul\n"),
            ("bigip.conf", &conf(&[("w", WRITER), ("r", READER)])),
            ("saved.txt", &conf(&[("w", WRITER)])),
        ],
    );
    for list in [
        "r.irul",
        "computed.irul",
        "rules",
        "@lists/both.txt",
        "bigip.conf",
    ] {
        let text = opt(&dir, &["w.irul", "--all-irules", list]);
        assert_eq!(text.trim_end(), WRITER.trim_end(), "{list}");
    }
    for list in ["w.irul", "@lists/one.txt", "saved.txt"] {
        let text = opt(&dir, &["w.irul", "--all-irules", list]);
        assert_eq!(text.trim_end(), EMPTY.trim_end(), "{list}");
    }
    let text = opt(&dir, &["w.irul", "r.irul", "--all-irules", "w.irul"]);
    assert!(
        text.contains("set mode a"),
        "the other input reads it: {text}"
    );
}

#[test]
fn a_list_with_a_gap_is_refused() {
    let dir = files(
        "gap",
        &[("w.irul", WRITER), ("list.txt", "w.irul\nmissing.irul\n")],
    );
    for list in ["missing.irul", "@list.txt", "@missing.txt"] {
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args(["opt", "w.irul", "--all-irules", list])
            .current_dir(&dir)
            .output()
            .expect("run tcl opt");
        assert!(!output.status.success(), "{list}");
        let error = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(error.contains("missing"), "{list}: {error}");
    }
}

/// What else took one file for every iRule.
#[test]
fn nothing_else_relies_on_one_file() {
    let exists = "when HTTP_REQUEST {\n    if {[info exists x]} { pool a } else { pool b }\n}\n";
    let sunk = "when HTTP_REQUEST {\n    set flag [HTTP::uri]\n    if {[HTTP::host] eq \"a\"} { \
                log local0. $flag }\n}\n";
    let overwritten = "when HTTP_REQUEST {\n    set v a\n    log local0. $v\n    set v b\n}\n";
    let uncalled = "proc h {} { return 1 }\nwhen HTTP_REQUEST {\n    pool a\n}\n";
    let feeds = "when HTTP_REQUEST {\n    set b [HTTP::uri]\n    set n $b\n    set n 2\n}\n";
    let dir = files(
        "rest",
        &[
            ("exists.irul", exists),
            ("sunk.irul", sunk),
            ("overwritten.irul", overwritten),
            ("uncalled.irul", uncalled),
            ("feeds.irul", feeds),
            (
                "calls.irul",
                "when HTTP_REQUEST {\n    call uncalled::h\n}\n",
            ),
        ],
    );
    for (name, source) in [
        ("exists.irul", exists),
        ("sunk.irul", sunk),
    ] {
        let text = opt(&dir, &[name]);
        assert_eq!(text.trim_end(), source.trim_end(), "{name}");
    }
    assert!(opt(&dir, &["overwritten.irul"]).contains("set v b"));
    let text = opt(&dir, &["uncalled.irul"]);
    assert_eq!(
        text,
        format!("# O124: Proc 'h' {NOTE}\n{}", uncalled.trim_end())
    );
    assert!(opt(&dir, &["feeds.irul"]).contains("set b [HTTP::uri]"));

    let all = |name| opt(&dir, &[name, "--all-irules", name]);
    assert!(all("exists.irul").contains("if {0}"));
    assert!(!all("overwritten.irul").contains("set v b"));
    assert!(all("uncalled.irul").contains("# proc h {}"));
    let called = opt(&dir, &["uncalled.irul", "--all-irules", "calls.irul"]);
    assert_eq!(called.trim_end(), uncalled.trim_end());
}

/// A store that the same handler replaces is dead whatever the others read.
#[test]
fn a_replaced_store_is_still_removed() {
    let source = "when HTTP_REQUEST {\n    set v a\n    set v b\n    log local0. $v\n}\n";
    let dir = files("replaced", &[("v.irul", source)]);
    let text = opt(&dir, &["v.irul"]);
    assert!(
        !text.contains("set v a") && text.contains("set v b"),
        "{text}"
    );
}
