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
//! for an imported class, after a redefinition, and of two procedures that had
//! one name in turn. The outputs quoted are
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

/// `(program, lines of the first procedure, lines of the second)`: the first
/// `proc` is on line 1, and a `rename` frees its name for the one on line 4.
const FREED_NAMES: [(&str, &[u64], &[u64]); 5] = [
    (
        "# plain
proc p {} {return old}
puts [p]
rename p oldp
proc p {} {return new}
puts [p]
puts [oldp]
proc main {} {p}
",
        &[1, 2, 3, 6],
        &[4, 5, 7],
    ),
    (
        "# absolute
proc ::p {} {return old}
puts [::p]
rename ::p ::oldp
proc ::p {} {return new}
puts [::p]
puts [::oldp]
proc main {} {::p}
",
        &[1, 2, 3, 6],
        &[4, 5, 7],
    ),
    (
        "namespace eval a {}
proc ::a::p {} {return old}
puts [a::p]
rename a::p a::oldp
proc ::a::p {} {return new}
puts [a::p]
puts [a::oldp]
proc main {} {a::p}
",
        &[1, 2, 3, 6],
        &[4, 5, 7],
    ),
    (
        "namespace eval a {
proc p {} {return old}
puts [p]
rename p oldp
proc p {} {return new}
puts [p]
puts [oldp]
}
puts [a::p]
puts [a::oldp]
",
        &[1, 2, 3, 6, 9],
        &[4, 5, 8],
    ),
    (
        "# deleted
proc p {} {return old}
puts [p]
rename p {}
proc p {} {return new}
puts [p]
proc main {} {p}
",
        &[1, 2, 3],
        &[4, 5, 6],
    ),
];

fn line_of(src: &str, line: u64) -> &str {
    src.lines().nth(usize::try_from(line).unwrap()).unwrap()
}

/// The column of the procedure's tail on `line`, a call or a declaration.
fn name_column(src: &str, line: u64) -> u32 {
    let text = line_of(src, line);
    let at = ["oldp]", "::p ", "::p]", "::p}", "p ", "p]", "p}"]
        .iter()
        .filter_map(|form| Some(text.find(form)? + form.len() - 2))
        .min()
        .unwrap();
    u32::try_from(at).unwrap()
}

#[test]
fn a_name_freed_by_a_rename_stands_for_two_procedures_3196() {
    for (src, first, second) in FREED_NAMES {
        for lines in [first, second] {
            for &line in lines {
                assert_eq!(
                    reference_lines(src, u32::try_from(line).unwrap(), name_column(src, line)),
                    lines,
                    "from line {line} of {src}"
                );
            }
        }
    }
}

/// The lines a rename from `line` edits.
fn renamed_lines(src: &str, line: u64) -> Vec<u64> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    let col = name_column(src, line);
    let edit = lsp.rename(&uri, u32::try_from(line).unwrap(), col, "fresh");
    let mut lines: Vec<u64> = edit["changes"][&uri]
        .as_array()
        .unwrap_or_else(|| panic!("no edits: {edit}"))
        .iter()
        .filter_map(|edit| edit["range"]["start"]["line"].as_u64())
        .collect();
    lines.sort_unstable();
    lines
}

#[test]
fn renaming_one_of_two_procedures_leaves_the_other_3196() {
    for (src, first, second) in FREED_NAMES {
        // `oldp` is the new name's own spelling, so its calls stay.
        let first: Vec<u64> = first
            .iter()
            .copied()
            .filter(|&line| !line_of(src, line).contains("oldp]"))
            .collect();
        assert_eq!(renamed_lines(src, 1), first, "{src}");
        assert_eq!(renamed_lines(src, 4), second, "{src}");
    }
}

#[test]
fn renaming_a_redefined_procedure_renames_every_declaration_3196() {
    let src = "# twice
proc p {} {return old}
puts [p]
proc p {} {return new}
puts [p]
";
    for line in 1..5 {
        assert_eq!(renamed_lines(src, line), [1, 2, 3, 4], "from line {line}");
    }
}
