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

/// #3452: a computed `call` may name any procedure of the rule.
#[test]
fn a_procedure_a_computed_call_may_name_is_kept() {
    for body in [
        "if {[HTTP::uri] eq \"/a\"} { set q r } else { set q s }\n    call $q d",
        "set q r\n    call $q d",
        "set q [string range [HTTP::uri] 1 end]\n    call $q d",
    ] {
        let source =
            format!("proc r {{n}} {{ log local0. $n }}\nwhen HTTP_REQUEST {{\n    {body}\n}}\n");
        let rewritten = optimised(&source);
        assert!(!rewritten.contains("O124"), "{source}\n---\n{rewritten}");
    }
}

/// #3453: another rule on the virtual server may read the variable.
#[test]
fn a_store_another_rule_may_read_is_kept() {
    let rewritten = statements_of(&optimised("when HTTP_REQUEST { set mode a }\n"));
    assert!(rewritten.contains("set mode a"), "{rewritten}");
}

/// #3457: a called procedure may change the variable through `upvar`.
#[test]
fn a_read_after_a_call_that_may_write_is_kept() {
    for (write, read) in [
        ("set v blue", "log local0. \"write $color\""),
        ("incr v", "if {$color == 1} { log local0. one }"),
    ] {
        let source = format!(
            "proc put {{n}} {{\n    upvar 1 $n v\n    {write}\n}}\nwhen HTTP_REQUEST {{\n    \
             set color 1\n    call put color\n    {read}\n}}\n"
        );
        let rewritten = statements_of(&optimised(&source));
        assert!(rewritten.contains(read), "{source}\n---\n{rewritten}");
    }
}

/// An event body, and a procedure it calls, run in the world the loaded rule
/// leaves, so what they compute from constants is folded.
#[test]
fn constants_fold_in_an_event_and_the_procedure_it_calls() {
    let rewritten = statements_of(&optimised(
        "proc p {} {\n    log local0. [expr {2 + 3}]\n}\nwhen HTTP_REQUEST {\n    call p\n    \
         log local0. [expr {010 + 1}]\n}\n",
    ));
    assert!(rewritten.contains("log local0. 5"), "{rewritten}");
    assert!(rewritten.contains("log local0. 9"), "{rewritten}");
}
