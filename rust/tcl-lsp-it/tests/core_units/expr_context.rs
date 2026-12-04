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

use tcl_ide_model::expr_context::expr_arg_context_at;
fn ctx(source: &str, line: u32, character: u32) -> bool {
    let line_index = tcl_lexer::LineIndex::new(source);
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    expr_arg_context_at(source, line, character, &line_index, registry.facts())
}

#[test]
fn expr_context_detected_for_the_unbraced_expr_form() {
    super::install_surfaces();
    assert!(ctx("set a [expr si", 0, 14));
}

#[test]
fn expr_context_detected_in_a_partially_typed_expr() {
    super::install_surfaces();
    let src = "set a [expr {si";
    assert!(ctx(src, 0, 15));
}

#[test]
fn expr_context_detected_in_if_and_while_conditions() {
    super::install_surfaces();
    assert!(ctx("if {si", 0, 6));
    assert!(ctx("while {ma", 0, 9));
    // `for`'s third word is the condition; its second is a body.
    assert!(ctx("for {set i 0} {si", 0, 17));
}

#[test]
fn expr_context_is_scoped_to_the_command_being_typed() {
    super::install_surfaces();
    let src = "if {$a > 1} { puts hi }\nputs si";
    assert!(!ctx(src, 1, 7));
}

#[test]
fn expr_context_not_detected_outside_expression_arguments() {
    super::install_surfaces();
    assert!(!ctx("si", 0, 2));
    assert!(!ctx("puts si", 0, 7));
    assert!(!ctx("set si", 0, 6));
    assert!(!ctx("if {1} {si", 0, 10));
    assert!(!ctx("set a [expr {[si", 0, 16));
}
