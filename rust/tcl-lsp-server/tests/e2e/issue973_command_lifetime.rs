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

//! #973: a command name deleted or renamed away stays gone in the settled
//! editor until the document establishes it again. Every fixture prints the
//! same output on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, with the
//! deleted call caught as `invalid command name`.

use serde_json::Value;

use crate::common::helpers::{hover_text, locations};
use crate::common::{Lsp, unique_uri};

fn w123_lines(diags: &[Value]) -> Vec<u64> {
    let mut lines: Vec<u64> = diags
        .iter()
        .filter(|d| d.get("code").and_then(Value::as_str) == Some("W123"))
        .filter_map(|d| d["range"]["start"]["line"].as_u64())
        .collect();
    lines.sort_unstable();
    lines
}

fn settled(src: &str) -> (Lsp, String, Vec<Value>) {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let diags = lsp.await_diagnostics(&uri);
    (lsp, uri, diags)
}

#[test]
fn deleted_rename_target_keeps_w123_in_the_settled_editor_issue_973() {
    let src = "namespace eval n {}\n\
               rename ::format ::n::builtin_format\n\
               namespace eval n {\n    \
                   puts [builtin_format %d 7]\n    \
                   proc ::n::builtin_format args {return local}\n    \
                   puts [builtin_format %b 5]\n    \
                   rename ::n::builtin_format {}\n    \
                   puts [catch {builtin_format %d 7}]\n\
               }\n\
               proc ::format args {return replacement}\n\
               puts [format %b 5]\n";
    let (mut lsp, uri, diags) = settled(src);
    assert_eq!(
        w123_lines(&diags),
        vec![7],
        "only the call after the deletion is unknown: {diags:?}"
    );
    assert!(
        locations(&lsp.definition(&uri, 7, 18)).is_empty(),
        "the deleted procedure must not be a definition target"
    );
    assert!(
        !hover_text(&lsp.hover(&uri, 7, 18)).contains("proc ::n::builtin_format"),
        "the deleted procedure must not hover at the deleted call"
    );
    let live = locations(&lsp.definition(&uri, 5, 11));
    assert_eq!(
        live.first().map(|loc| loc.range["start"]["line"].clone()),
        Some(Value::from(4)),
        "the live call still reaches the local procedure: {live:?}"
    );
}

#[test]
fn recreated_commands_do_not_cover_the_deleted_interval_issue_973() {
    let procedure = "proc helper {} {return first}\n\
                     puts [helper]\n\
                     rename helper {}\n\
                     puts [catch {helper}]\n\
                     proc helper {} {return revived}\n\
                     puts [helper]\n";
    let (_lsp, _uri, diags) = settled(procedure);
    assert_eq!(w123_lines(&diags), vec![3], "procedure: {diags:?}");

    let alias = "proc target {value} {return $value}\n\
                 interp alias {} forwarded {} target\n\
                 puts [forwarded live]\n\
                 interp alias {} forwarded {}\n\
                 puts [catch {forwarded retired}]\n\
                 interp alias {} forwarded {} target\n\
                 puts [forwarded revived]\n";
    let (_lsp, _uri, diags) = settled(alias);
    assert_eq!(w123_lines(&diags), vec![4], "alias: {diags:?}");

    let class = "oo::class create Sample {}\n\
                 rename Sample {}\n\
                 puts [catch {Sample new}]\n\
                 oo::class create Sample {}\n\
                 puts [info object class [Sample new]]\n";
    let (_lsp, _uri, diags) = settled(class);
    assert_eq!(w123_lines(&diags), vec![2], "class: {diags:?}");
}

#[test]
fn rename_chain_keeps_live_targets_and_rejects_old_slots_issue_973() {
    let src = "proc helper {value} {return $value}\n\
               rename helper saved\n\
               puts [saved before]\n\
               rename saved current\n\
               puts [current moved]\n\
               puts [catch {saved gone}]\n\
               rename current {}\n\
               puts [catch {current retired}]\n";
    let (mut lsp, uri, diags) = settled(src);
    assert_eq!(
        w123_lines(&diags),
        vec![5, 7],
        "both vacated names are unknown: {diags:?}"
    );
    for (line, col) in [(2, 7), (4, 7)] {
        let found = locations(&lsp.definition(&uri, line, col));
        assert_eq!(
            found.first().map(|loc| loc.range["start"]["line"].clone()),
            Some(Value::from(0)),
            "the live name at line {line} reaches the original procedure: {found:?}"
        );
    }
    for (line, col) in [(5, 14), (7, 14)] {
        assert!(
            locations(&lsp.definition(&uri, line, col)).is_empty(),
            "the vacated name at line {line} has no definition"
        );
    }
}

#[test]
fn vacated_absolute_names_are_unknown_until_recreated_issue_973() {
    let src = "proc helper {value} {return $value}\n\
               rename ::helper ::saved\n\
               puts [::saved before]\n\
               rename ::saved ::current\n\
               puts [::current moved]\n\
               puts [catch {::saved gone}]\n\
               rename ::current {}\n\
               puts [catch {::current retired}]\n\
               oo::class create ::Sample {}\n\
               rename ::Sample {}\n\
               puts [catch {::Sample new}]\n\
               oo::class create ::Sample {}\n\
               puts [::Sample new]\n";
    let (mut lsp, uri, diags) = settled(src);
    assert_eq!(
        w123_lines(&diags),
        vec![5, 7, 10],
        "the vacated slots and the class gap are unknown: {diags:?}"
    );
    for (line, col) in [(5, 16), (7, 16), (10, 16)] {
        assert!(
            locations(&lsp.definition(&uri, line, col)).is_empty(),
            "the vacated name at line {line} has no definition"
        );
    }
    let live = locations(&lsp.definition(&uri, 12, 9));
    assert_eq!(
        live.first().map(|loc| loc.range["start"]["line"].clone()),
        Some(Value::from(11)),
        "the recreated class is the target: {live:?}"
    );
}

#[test]
fn a_body_alias_reestablishes_a_deleted_name_in_the_settled_editor_issue_973() {
    // tclsh 8.4.20 to 9.1.0 print `target`: `caller` re-establishes `a`
    // before calling it.
    let src = "proc target {} {return target}\n\
               interp alias {} a {} target\n\
               rename a {}\n\
               proc caller {} {interp alias {} a {} target; a}\n\
               puts [caller]\n";
    let (_lsp, _uri, diags) = settled(src);
    assert_eq!(w123_lines(&diags), Vec::<u64>::new(), "{diags:?}");
}
