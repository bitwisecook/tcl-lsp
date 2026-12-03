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

//! Moved from `tcl-compiler/src/cfg.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use tcl_compiler::command_binding::cfg::*;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;

#[test]
fn module_construction() {
    crate::install_surfaces();
    let top = Function::new("::top", "entry_1");
    let proc = Function::new("::greet", "entry_2");
    let registry = tcl_registry::CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let original = tcl_compiler::lowering::lower_to_ir("proc greet {} {}", registry.facts());
    let id = tcl_compiler::interprocedural::test_body_identity::fixture_id(
        &original.procedures,
        "::greet",
    );
    let module = CfgModule {
        top_level: top,
        procedures: HashMap::from([(id, proc)]),
        declared_frame_procedures: HashMap::new(),
    };
    assert_eq!(module.top_level.name, "::top");
    assert!(fixture_id_if_present(&module.procedures, "::greet").is_some());
}
