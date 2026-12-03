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

//! Expression typing: operators, math functions, literal operands and deep nesting.

use super::*;

#[test]
fn expression_contents_types_use_original_element_and_literal_name_reads() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for (source, expected) in [
        (
            "proc f {} {set {$b} [expr {7<<1}]; set b [list x]; return [expr {${$b}}]}; f",
            TclType::Int,
        ),
        (
            "proc f {} {set a(k) [expr {7.5}]; return [expr {${a(k)}}]}; f",
            TclType::Double,
        ),
        (
            "proc f {} {set k k; set a(k) [expr {7.5}]; return [expr {$a($k)}]}; f",
            TclType::Double,
        ),
    ] {
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            source,
            registry.facts(),
            false,
        );
        assert_eq!(
            unit.function("::f").unwrap().return_type.tcl_type(),
            Some(expected),
            "{source}"
        );
    }
}

#[test]
fn written_container_reads_keep_raw_and_braced_variable_identity() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for word in ["$items", "${items}"] {
        let source = format!(
            "proc f {{raw}} {{set items [list [expr {{$raw<<1}}]]; return [lindex {word} 0]}}; f 7"
        );
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            &source,
            registry.facts(),
            false,
        );
        assert_eq!(
            unit.function("::f").unwrap().return_type.tcl_type(),
            Some(TclType::Int),
            "{source}"
        );
    }
}
