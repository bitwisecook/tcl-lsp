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
//! W210 after a script the program builds, and in the order the words of a
//! command run.

mod common;
#[path = "common/unset_reads.rs"]
mod unset_reads;

use unset_reads::{Case, check, missed, right};

/// The words of `return` are read in the order they run, whatever they set.
#[test]
fn w210_a_read_in_return_after_another_command_3774() {
    const CASES: &[Case] = &[
        right("proc p {} {return [set q 1; string length $r]}\np", &["r"]),
        right("proc p {} {return [list [set q 1] $r]}\np", &["r"]),
        right("proc p {} {return \"[append q 2]$r\"}\np", &["r"]),
        right(
            "proc p {c} {return [if {$c eq {a}} {set q 1}; list $r]}\np a",
            &["r"],
        ),
        right(
            "proc p {c} {if {$c} {set r 1}; return [lappend q 1; list $r]}\np 0",
            &["r"],
        ),
        right(
            "proc p {} {set r 1; unset r; return [set q 1; list $r]}\np",
            &["r"],
        ),
        right("proc p {} {return [set r 1; string length $r]}\np", &[]),
        right("proc p {r} {return [set q 1; string length $r]}\np a", &[]),
        right(
            "proc p {} {foreach j {1 2} {set r $j}; return [set q 1; list $r]}\np",
            &[],
        ),
        right(
            "set r 1\nproc p {} {global r; return [set q 1; list $r]}\np",
            &[],
        ),
        // No bracket here writes, so no order is read.
        missed("proc p {} {return [puts x; expr {$r}]}\np", &["r"]),
    ];
    check(CASES);
}
