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

use tcl_compiler::compilation_unit::CompilationUnit;

/// A root script variable read by `eval` keeps unknown contents: a
/// standalone unit reports it, and a supplied unit reports it once a read
/// trace is attached.
#[test]
fn unknown_source_read_keeps_requested_operand_and_point_ownership() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let standalone = CompilationUnit::build_standalone_for("eval $x", registry.facts(), false);
    assert_ne!(
        crate::unit_p09::taint::taint_codes(&standalone, registry),
        [] as [tcl_core_types::DiagCode; 0]
    );
    let traced = CompilationUnit::build_for(
        "trace add variable x read callback\neval $x",
        registry.facts(),
        false,
    );
    assert_ne!(
        crate::unit_p09::taint::taint_codes(&traced, registry),
        [] as [tcl_core_types::DiagCode; 0]
    );
}
