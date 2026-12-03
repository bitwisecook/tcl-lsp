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
use tcl_registry::CommandRegistry;

/// A profileless registry still selects the authored `eval` sink: tainted
/// input reaching it is reported.
#[test]
fn present_profileless_source_sink_owner_is_terminal_before_legacy_metadata() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert!(registry.profile().is_none());
    let unit = CompilationUnit::build_for("set x [gets stdin]\neval $x", registry.facts(), false);
    assert!(
        !crate::unit_p09::taint::taint_codes(&unit, &registry).is_empty(),
        "the selected profileless eval sink reports its tainted operand"
    );
    let clean = CompilationUnit::build_for("set x SAFE\neval $x", registry.facts(), false);
    assert_eq!(
        crate::unit_p09::taint::taint_codes(&clean, &registry),
        [] as [tcl_core_types::DiagCode; 0]
    );
}
