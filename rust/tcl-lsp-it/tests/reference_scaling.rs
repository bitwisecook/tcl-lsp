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
//! Finding a method's references takes time in proportion to its class.

use std::fmt::Write;
use std::time::{Duration, Instant};
use tcl_diagnostics::analyser::Analyser;
use tcl_ide_edit::original_member_rename::original_member_occurrence_census;
use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;
use tcl_ide_nav::references::{readonly_reference_report, references};
use tcl_registry::model::ingress::resolve_environment;

const GROWTH: usize = 4;

fn class_of(methods: usize) -> String {
    let mut src = String::from("oo::class create Big {\n    method m0 {} {}\n");
    for i in 1..=methods {
        writeln!(
            src,
            "    method m{i} {{}} {{ my m{}; my m0 }}",
            i.saturating_sub(1)
        )
        .expect("a string takes writes");
    }
    src + "}\n"
}

/// The shortest of three searches for the callers of `m0`, by position and by
/// declaration. Each starts from a fresh analysis, whose time is not counted.
fn search_time(methods: usize) -> Duration {
    let source = class_of(methods);
    // `m1` calls `m0` twice.
    let calls = methods + 1;
    (0..3)
        .map(|_| {
            let analysis = Analyser::new().analyse(&source, "tcl8.6");
            let class = analysis.original_class_declarations().next().unwrap();
            let method = class
                .metadata()
                .original_members
                .declarations()
                .next()
                .unwrap();
            let start = Instant::now();
            let found = references(
                &source,
                resolve_environment("tcl8.6").analyser_profile(),
                1,
                11,
                &analysis,
                false,
            );
            let identity =
                OriginalDeclarationIdentity::for_method("", &source, &analysis, class, method)
                    .unwrap();
            let report = readonly_reference_report(
                &identity,
                &source,
                &analysis,
                true,
                Some(original_member_occurrence_census),
            )
            .unwrap();
            let taken = start.elapsed();
            assert_eq!(found.len(), calls);
            assert_eq!(report.spans().len(), calls);
            taken
        })
        .min()
        .expect("three searches")
}

/// The issue is #3552.
#[test]
fn a_larger_class_is_searched_in_proportion() {
    tcl_catalogue::install().expect("the shipped surface set installs");
    search_time(1);
    let size = 50;
    let small = search_time(size);
    let large = search_time(size * GROWTH);
    println!("{size}: {small:?}, {}: {large:?}", size * GROWTH);
    // Quadratic work alone would take 16 times as long.
    assert!(
        large < small * 6,
        "{size} methods took {small:?} and {} took {large:?}",
        size * GROWTH
    );
}
