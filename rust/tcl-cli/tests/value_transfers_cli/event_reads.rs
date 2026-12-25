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

//! W210 and W211 on variables one iRules event sets for another.

use super::diagnostics_at;

fn found(source: &str, code: &str) -> Vec<(u64, u64)> {
    diagnostics_at(source, "f5-irules", &["W210"])
        .into_iter()
        .filter(|(_, _, found)| found == code)
        .map(|(line, column, _)| (line, column))
        .collect()
}

fn in_a_later_event(procedure: &str, read: &str) -> Vec<(u64, u64)> {
    found(
        &format!(
            "{procedure}\nwhen CLIENT_ACCEPTED {{ set v a1 }}\nwhen HTTP_REQUEST {{ {read} }}\n"
        ),
        "W211",
    )
}

#[test]
fn w211_counts_a_procedure_that_reads_its_callers_variable_3393() {
    let linked = "proc z {n} { upvar $n x; log local0. $x }";
    let shifted = "proc z {} { uplevel 1 {log local0. $v} }";
    for (procedure, read) in [
        (linked, "call z v"),
        (linked, "if {[call z v]} { log local0. hi }"),
        (shifted, "call z"),
    ] {
        assert_eq!(in_a_later_event(procedure, read), [], "{procedure} {read}");
    }
    assert_eq!(in_a_later_event(linked, "call z w"), [(2, 28)]);
    assert_eq!(
        in_a_later_event("proc z {} { log local0. hi }", "call z"),
        [(2, 28)]
    );
}

#[test]
fn w211_counts_an_indirect_read_in_a_later_event_3397() {
    for read in [
        "upvar 0 v w; log local0. $w",
        "set n v; log local0. [set $n]",
        "log local0. [info vars]",
        "log local0. [info exists v]",
    ] {
        assert_eq!(in_a_later_event("", read), [], "{read}");
    }
    for read in ["log local0. hi", "set v b1; log local0. $v"] {
        assert_eq!(in_a_later_event("", read), [(2, 28)], "{read}");
    }
    let array = "when CLIENT_ACCEPTED { set v(k) a1 }\nwhen HTTP_REQUEST { log local0. ";
    for query in ["get", "names", "size", "exists"] {
        assert_eq!(found(&format!("{array}[array {query} v] }}\n"), "W211"), []);
    }
}

#[test]
fn w210_a_handler_that_reads_before_any_store_3413() {
    let source = "when CLIENT_ACCEPTED {\n    pool $v\n}\nwhen HTTP_REQUEST {\n    set v 1\n}\n\
                  when HTTP_RESPONSE {\n    log local0. $v\n}\n";
    assert_eq!(found(source, "W210"), [(2, 10)]);
}
