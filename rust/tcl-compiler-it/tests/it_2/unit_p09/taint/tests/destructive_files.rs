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

//! W313: destructive `file` subcommands on variable paths, normalisation and guards.

use super::*;

/// The W313 reports for the top-level script of `source`, through the
/// public `find_destructive_file_warnings` over the solved top-level taints
/// of the Tcl 8.6 unit built with its captured native entry.
fn w313_warnings(source: &str) -> Vec<TaintWarning> {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let registry = context.commands();
    let (_owner, unit) = retained_warning_unit(source, &context);
    let unit = unit.with_interprocedural(registry.facts(), None);
    let solved =
        tcl_compiler::taint_interproc::solve_interprocedural_taints(&unit, registry.facts(), None);
    find_destructive_file_warnings(
        &unit.top_level.cfg,
        &unit.top_level.ssa,
        &solved.top_taints,
        &unit.top_level.sccp.executable_blocks,
        registry.facts(),
        None,
    )
}

#[test]
fn w313_variable_path_to_file_delete() {
    crate::install_surfaces();
    let w = w313_warnings("file delete $p");
    let d = w.iter().find(|w| w.code == DiagCode::W313).expect("W313");
    assert_eq!(d.variable, "p");
    assert!(
        d.message
            .contains("file delete with a variable path ($p) risks path-traversal"),
        "{}",
        d.message
    );
}

#[test]
fn w313_normalised_path_gets_softer_message() {
    crate::install_surfaces();
    let w = w313_warnings("set p [file normalize $base]\nfile delete $p");
    let d = w.iter().find(|w| w.code == DiagCode::W313).expect("W313");
    assert!(
        d.message.contains("file delete with normalised path ($p)"),
        "{}",
        d.message
    );
    // The `[string match …]` example must interpolate the variable
    // name (`${p}`), not render the literal placeholder `${name}`.
    assert!(
        d.message.contains("[string match \"$base/*\" ${p}]"),
        "{}",
        d.message
    );
    assert!(!d.message.contains("${name}"), "{}", d.message);
}

#[test]
fn w313_silent_for_literal_path() {
    crate::install_surfaces();
    // `file delete /tmp/foo` has no variable path argument.
    assert_eq!(w313_warnings("file delete /tmp/foo").len(), 0);
}
