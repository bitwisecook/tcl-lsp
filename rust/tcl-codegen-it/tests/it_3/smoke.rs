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

/// The pipeline end to end: lower, build the CFG, emit bytecode.
#[test]
fn smoke_emits_bytecode_for_a_script() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let config = tcl_lexer::LexerConfig::default();
    let ir = tcl_compiler::lowering::lower_script_module_for_bytecode(
        "set x 1\nputs $x\n",
        "",
        registry.facts(),
        config,
        None,
        false,
    );
    let cfg = tcl_compiler::cfg_builder::build_cfg_codegen_with_registry_and_config(
        &ir,
        false,
        registry.facts(),
        config,
    );
    let module = tcl_codegen::codegen::codegen_module(&cfg, &ir, registry.facts()).expect("emits");
    assert_ne!(
        module.top_level.instructions,
        [] as [tcl_bytecode::Instruction; 0]
    );
}
