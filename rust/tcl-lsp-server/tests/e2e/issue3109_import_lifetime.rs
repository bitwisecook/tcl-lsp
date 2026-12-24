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

//! #3109: a call to a qualified import keeps its navigation when the import
//! is renamed or deleted later. On tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
//! 9.1.0 the first `dst::p` runs `::src::p`, the call after the deletion is
//! `invalid command name`, and `::src::p` itself stays live.

use crate::common::helpers::locations;
use crate::common::{Lsp, unique_uri};

fn reference_lines_from_source(src: &str) -> Vec<u64> {
    reference_lines_at(src, 0, 25)
}

/// References to the procedure declared on `line`:`col`, by line.
fn reference_lines_at(src: &str, line: u32, col: u32) -> Vec<u64> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    locations(&lsp.references(&uri, line, col, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .collect()
}

#[test]
fn an_alias_over_the_moved_import_source_takes_its_later_calls_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the import follows `::src::p` to `::src::pp`,
    // and the alias that replaces it there takes `dst::p` to `other`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         puts [dst::p]\n\
         rename ::src::p ::src::pp\n\
         interp alias {} ::src::pp {} ::other\n\
         puts [dst::p]\n",
    );
    assert!(
        lines.contains(&3),
        "the call before the move runs `::src::p`: {lines:?}"
    );
    assert!(
        !lines.contains(&6),
        "the call after the alias runs `::other`: {lines:?}"
    );
}

#[test]
fn a_procedure_over_a_later_alias_takes_the_import_back_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the import follows `::src::p` through the alias
    // to the procedure declared over it, so `dst::p` returns `new`.
    let lines = reference_lines_at(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         interp alias {} ::src::p {} ::other\n\
         proc ::src::p {} {return new}\n\
         puts [dst::p]\n\
         rename dst::p {}\n",
        4,
        12,
    );
    assert!(
        lines.contains(&5),
        "the call runs the new `::src::p`: {lines:?}"
    );
}
