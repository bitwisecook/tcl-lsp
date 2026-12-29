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
//! Reading a file takes time in proportion to its length, whether it grows in
//! commands, in procedures or in classes.

use std::fmt::Write;
use std::time::{Duration, Instant};
use tcl_diagnostics::analyser::Analyser;
use tcl_unit::compilation_unit::{CompilationUnit, UnitBuildOptions};

const GROWTH: usize = 4;

type Shape = fn(usize) -> String;

fn conditions(count: usize) -> String {
    let mut src = String::from("proc p {x} {\n");
    for i in 0..count {
        writeln!(src, "    if {{$x > {i}}} {{ set v{i} $x }}").expect("a string takes writes");
    }
    src + "}\n"
}

fn command_conditions(count: usize) -> String {
    let mut src = String::from("proc p {} {\n");
    for i in 0..count {
        writeln!(
            src,
            "    if {{[test {i} 0 a]}} {{\n        emit x{i}\n    }}"
        )
        .expect("a string takes writes");
    }
    src + "}\n"
}

fn procedures(count: usize) -> String {
    let mut src = String::new();
    for i in 0..count {
        writeln!(
            src,
            "proc p{i} {{a b}} {{\n    set c [expr {{$a + $b}}]\n    return $c\n}}"
        )
        .expect("a string takes writes");
    }
    src
}

fn subclasses(count: usize) -> String {
    let mut src = String::from("oo::class create Base {}\n");
    for i in 0..count {
        writeln!(
            src,
            "oo::class create C{i} {{\n    superclass Base\n    method get {{}} {{ return {i} }}\n}}"
        )
        .expect("a string takes writes");
    }
    src
}

/// The shorter of two runs, which other work on the machine disturbs least.
fn reading_time(source: &str) -> Duration {
    (0..2)
        .map(|_| {
            let start = Instant::now();
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            assert_ne!(analysis.command_invocations.len(), 0);
            start.elapsed()
        })
        .min()
        .expect("two runs")
}

/// The issues are #3462 and #3181.
#[test]
fn a_longer_file_takes_time_in_proportion() {
    tcl_catalogue::install().expect("the shipped surface set installs");
    reading_time(&conditions(1));
    let shapes: [(&str, Shape, usize); 4] = [
        ("conditions", conditions, 40),
        ("command conditions", command_conditions, 40),
        ("procedures", procedures, 20),
        ("subclasses", subclasses, 20),
    ];
    for (shape, source, size) in shapes {
        let short = reading_time(&source(size));
        let long = reading_time(&source(size * GROWTH));
        // Quadratic work alone would take 16 times as long.
        assert!(
            long < short * 6,
            "{shape}: {size} took {short:?} and {} took {long:?}",
            size * GROWTH
        );
    }
}

/// The analysis cannot follow a loop over `info procs`, so the taint check
/// reads such a loop again as a script of its own, once rather than at every
/// level.
#[test]
fn a_loop_that_stays_unknown_is_not_read_again_and_again() {
    tcl_catalogue::install().expect("the shipped surface set installs");
    let source = "proc list_procs {} {
    set found {}
    foreach ns [namespace children ::] {
        foreach p [info procs ${ns}::*] { lappend found $p }
    }
    return $found
}
";
    let input = Analyser::new()
        .analyse(source, "tcl8.6")
        .resolved_input
        .expect("the analysis states its input");
    let registry = input.borrowed_context_registry().commands().facts();
    let start = Instant::now();
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry,
            defer_top_level: true,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    let building = start.elapsed();
    let start = Instant::now();
    let report =
        tcl_unit::taint::taint_warning_report_for_cu(&unit, registry, Some(input.unit_profile()));
    let checking = start.elapsed();
    assert_eq!(report.warnings, []);
    assert!(
        checking < building * 20,
        "building took {building:?} and checking {checking:?}"
    );
}
