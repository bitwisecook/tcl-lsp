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

//! #3196: references of an imported command when its slot is aliased twice,
//! when its source is replaced by an import, through an alias of the import,
//! for an imported class and after a redefinition. The outputs quoted are
//! those of tclsh 8.4.20 (8.6.18 for the class), 8.6.18, 9.0.5 and 9.1.0.

use crate::common::helpers::locations;
use crate::common::{Lsp, unique_uri};

/// The lines of the references of the name at `line` and `col`.
fn reference_lines(src: &str, line: u32, col: u32) -> Vec<u64> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    let mut lines: Vec<u64> = locations(&lsp.references(&uri, line, col, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

const TWICE_ALIASED: &str = "namespace eval src {proc p {} {return src}; namespace export p}
proc other {} {return other}
proc third {} {return third}
namespace eval dst {namespace import ::src::p}
interp alias {} ::dst::p {} ::other
puts [dst::p]
interp alias {} ::dst::p {} ::third
";

#[test]
fn a_call_between_two_aliases_runs_the_first_3196() {
    // `other`
    let lines = reference_lines(TWICE_ALIASED, 0, 25);
    assert!(!lines.contains(&5), "{lines:?}");
    let source_slot = TWICE_ALIASED.replace("::dst::p {}", "::src::p {}");
    let lines = reference_lines(&source_slot, 0, 25);
    assert!(!lines.contains(&5), "{lines:?}");
}

#[test]
fn a_forced_import_over_the_source_moves_the_chain_3196() {
    let src = "namespace eval src {proc p {} {return src}; namespace export p}
namespace eval other {proc p {} {return other}; namespace export p}
namespace eval dst {namespace import ::src::p}
namespace eval src {namespace import -force ::other::p}
puts [dst::p]
";
    // `other`
    let lines = reference_lines(src, 0, 25);
    assert!(!lines.contains(&4), "{lines:?}");
    let lines = reference_lines(src, 1, 27);
    assert!(lines.contains(&4), "{lines:?}");
}

#[test]
fn an_alias_of_an_import_is_a_reference_from_the_import_3196() {
    let src = "namespace eval a {proc p {} {return 1}; namespace export p}
namespace eval b {namespace import ::a::p}
interp alias {} ::top {} ::b::p
puts [top]
puts [b::p]
";
    let lines = reference_lines(src, 4, 9);
    assert_eq!(lines, [0, 1, 2, 3, 4]);
}

#[test]
fn an_imported_class_lists_its_import_3196() {
    let src = "namespace eval src {oo::class create C {method m {} {}}; namespace export C}
namespace eval dst {namespace import ::src::C}
puts [dst::C new]
";
    let lines = reference_lines(src, 2, 12);
    assert_eq!(lines, [0, 1, 2]);
}

#[test]
fn a_call_before_a_redefinition_lists_its_own_declaration_3196() {
    let src = "namespace eval a {proc p {} {return 1}; namespace export p}
namespace eval b {namespace import ::a::p}
puts [b::p]
proc ::a::p {} {return 2}
puts [b::p]
";
    let lines = reference_lines(src, 2, 9);
    assert!(lines.contains(&0) && lines.contains(&2), "{lines:?}");
}
