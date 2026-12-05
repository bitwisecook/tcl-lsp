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

//! Analysing one file grows linearly in the calls it makes to its own
//! procedures, including a procedure that writes globals on every call, as
//! tcllib's `support/installation/modules.tcl` does.

use std::fmt::Write;
use tcl_diagnostics::analyser::Analyser;

const STEP: usize = 16;

fn registrations(calls: usize) -> String {
    let mut src = String::from(
        "proc Module {m pkg doc} {\n\
         \x20   global modules guide\n\
         \x20   lappend modules $m\n\
         \x20   set guide($m,pkg) $pkg\n\
         \x20   set guide($m,doc) $doc\n\
         \x20   return\n\
         }\n\
         set modules [list]\n\
         array set guide {}\n",
    );
    for call in 0..calls {
        writeln!(src, "Module mod{call} _tcl _man").expect("a string takes writes");
    }
    src
}

/// Variable-table work for one analysis, on this thread.
fn table_work(calls: usize) -> u64 {
    let source = registrations(calls);
    let before = tcl_names::variable::cell_table_work();
    let analysis = Analyser::new().analyse(&source, "tcl8.6");
    assert!(
        analysis
            .command_invocations
            .iter()
            .filter(|invocation| invocation.name == "Module")
            .count()
            >= calls
    );
    tcl_names::variable::cell_table_work() - before
}

#[test]
fn global_writing_calls_take_linear_table_work() {
    tcl_catalogue::install().expect("the shipped surface set installs");
    let [one, two, three] = [STEP, 2 * STEP, 3 * STEP].map(table_work);
    let first = two - one;
    let second = three - two;
    // Equal for linear work; a quadratic term makes the second step 5/3 of the
    // first.
    assert!(
        second * 4 <= first * 5,
        "work per {STEP} calls grew from {first} to {second} ({one}, {two}, {three})"
    );
}
