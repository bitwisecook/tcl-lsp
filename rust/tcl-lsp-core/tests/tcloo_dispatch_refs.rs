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

//! References and go-to-definition for dispatch shapes that reach a `TclOO`
//! member or a proc indirectly: `next` / `nextto` chains, object-receiver
//! callbacks, class-object receivers and ensemble subcommands.
//!
//! Every snippet's runtime behaviour is pinned against tclsh 8.6.18 and
//! 9.0.4 (identical on both unless a test says otherwise).

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::references::references;

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, dialect).clone()
}

fn profile(dialect: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
}

fn starts(ranges: &[LspRange]) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = ranges
        .iter()
        .map(|r| (r.start_line, r.start_character))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Reference starts (0-based, declaration included) from `line:col`.
fn refs_in(src: &str, dialect: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
    let analysis = analyse(src, dialect);
    starts(&references(
        src,
        profile(dialect),
        line,
        col,
        &analysis,
        true,
    ))
}

fn refs(src: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
    refs_in(src, "tcl8.6", line, col)
}

// #2596 — `next` / `nextto` reach the overridden implementation.

const NEXT_SRC: &str = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n    method greet {} { return [next] }\n}\n";

#[test]
fn next_is_a_reference_to_the_overridden_method_2596() {
    assert_eq!(refs(NEXT_SRC, 1, 12), vec![(1, 11), (5, 30)]);
}

#[test]
fn next_is_not_a_reference_to_the_enclosing_method_2596() {
    assert_eq!(refs(NEXT_SRC, 5, 12), vec![(5, 11)]);
}

#[test]
fn nextto_is_a_reference_to_the_named_class_method_2596() {
    let src = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n    method greet {} { nextto Base }\n}\n";
    assert_eq!(refs(src, 1, 12), vec![(1, 11), (5, 22)]);
    assert_eq!(refs(src, 5, 12), vec![(5, 11)]);
}

/// A mixin's `next` continues into the class it is mixed into (`m>c`).
#[test]
fn mixin_next_reaches_the_class_it_is_mixed_into_2596() {
    let src = "oo::class create M {\n    method greet {} { return \"m>[next]\" }\n}\noo::class create C {\n    mixin M\n    method greet {} { return c }\n}\n";
    assert!(refs(src, 5, 12).contains(&(1, 33)));
    assert_eq!(refs(src, 1, 12), vec![(1, 11)]);
}

/// Unchanged: a constructor's `next` is a reference to the superclass's
/// constructor.
#[test]
fn constructor_next_stays_a_superclass_constructor_reference_2596() {
    let src = "oo::class create P {\n    constructor {} { puts pc }\n}\noo::class create Q {\n    superclass P\n    constructor {} { next }\n}\n";
    assert_eq!(refs(src, 1, 6), vec![(1, 4), (5, 21)]);
}
