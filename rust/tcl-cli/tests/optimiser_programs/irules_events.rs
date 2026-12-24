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

//! `tcl opt` keeps what another iRules event uses. No reference interpreter
//! runs an iRule, so these read the rewritten text.

use crate::common::run_tcl;
use crate::rewrite::statements_of;

fn optimised(source: &str) -> String {
    run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        "f5-irules",
    ])
}

fn assert_store_is_kept(store: &str, writer: &str, read: &str, reader: &str) {
    let source = format!("when {writer} {{\n    {store}\n}}\nwhen {reader} {{\n    {read}\n}}\n");
    let rewritten = statements_of(&optimised(&source));
    assert!(rewritten.contains(store), "{source}\n---\n{rewritten}");
}

/// #3166, #3358: a later event may read the variable in any nested script.
#[test]
fn a_store_a_later_event_reads_is_kept() {
    for read in [
        "if {[catch {pool $mode}]} { reject }",
        "if {[catch {HTTP::header insert X $mode} err]} { log local0. $err }",
        "if {[catch {string length $mode} n]} { log local0. $n }",
        "after 100 { log local0. $mode }",
        "set r [eval {set mode}]; log local0. $r",
        "eval {log local0. $mode}",
        "log local0. [subst {$mode}]",
        "if {[string match \"a*\" $mode]} { log local0. one }",
        "while {$mode < 3} { incr mode }",
        "for {} {$mode < 3} {incr mode} {}",
        "if {[call proc $mode]} { pool a }",
        "if {[class match $mode equals c]} { pool a }",
        "if {[HTTP::header value $mode] eq \"x\"} { pool a }",
        "if {[expr {$mode ? 1 : 0}]} { pool a }",
        "switch -- [string tolower $mode] {a { pool a }}",
        "if {\"$mode\" eq \"1\"} { pool a }",
        "if \"$mode == 1\" { pool a }",
    ] {
        assert_store_is_kept("set mode 1", "CLIENT_ACCEPTED", read, "HTTP_REQUEST");
    }
    assert_store_is_kept(
        "set mode(a) 1",
        "CLIENT_ACCEPTED",
        "if {$mode(a)} { pool a }",
        "HTTP_REQUEST",
    );
}

/// #3390: an event runs again for the next request on the connection.
#[test]
fn a_store_the_next_request_reads_is_kept() {
    let read = "if {[info exists authed]} { pool a }";
    for writer in ["HTTP_RESPONSE", "LB_SELECTED"] {
        assert_store_is_kept("set authed 1", writer, read, "HTTP_REQUEST");
    }
    let source = format!("when HTTP_REQUEST {{\n    {read}\n    set authed 1\n}}\n");
    let rewritten = statements_of(&optimised(&source));
    assert!(rewritten.contains("set authed 1"), "{rewritten}");
}

/// #3167: a procedure any substitution calls is not reported as uncalled.
#[test]
fn a_procedure_a_substitution_calls_is_kept() {
    for body in [
        "switch [call p] { 1 { log local0. a } default { log local0. b } }",
        "foreach x [call p] { log local0. $x }",
        "set a(0) x\n    log local0. $a([call p])",
        "log local0. \"{[call p]}\"",
    ] {
        let source = format!("proc p {{}} {{ return 1 }}\nwhen HTTP_REQUEST {{\n    {body}\n}}\n");
        let rewritten = optimised(&source);
        assert!(!rewritten.contains("O124"), "{source}\n---\n{rewritten}");
    }
}
