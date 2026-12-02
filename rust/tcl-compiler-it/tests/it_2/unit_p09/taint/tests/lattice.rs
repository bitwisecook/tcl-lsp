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

//! `TaintLattice` operations: constructors, joins, safe masks, rendered-property colours and the registry colour bridge.

use super::*;

/// Rendered-property colouring: a value starting with `/` should
/// pick up `PATH_PREFIXED` (implying `NON_DASH_PREFIXED`).
#[test]
fn rendered_props_colour_slash_value_path_prefixed() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();

    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let cu = CompilationUnit::build_for("set path /etc/hosts", registry.facts(), false);
    let fu = cu.function("::top").unwrap();
    let entry = fu
        .taints
        .iter()
        .find(|((n, _), _)| fu.ssa.var_name(*n) == "path")
        .expect("path taint entry");
    assert!(
        entry.1.colours.contains(TaintColour::PATH_PREFIXED),
        "expected PATH_PREFIXED colour on /-prefixed literal",
    );
}
