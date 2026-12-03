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

//! Public-API observations shared by package P10's rewritten tests.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::var_escape::cfg_propagation::state::CfgEscapeResult;
use tcl_compiler::var_escape::cfg_propagation::walker::analyse_cfg_function_with_registry;
use tcl_compiler::var_escape::types::{EscapeTag, ProcEscapeSummary};
use tcl_compiler::var_escape::walker::analyse_script_with_registry;

/// The intra-procedural escape summary of `source`'s top level, lowered
/// and analysed under `dialect`'s shipped registry.
pub fn top_level_escape(source: &str, dialect: &str) -> ProcEscapeSummary {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let module = lower_to_ir(source, registry.facts());
    analyse_script_with_registry(
        &module.top_level,
        std::iter::empty::<String>(),
        registry.facts(),
    )
}

/// The intra-procedural escape summary of procedure `name`'s body in
/// `source`, lowered and analysed under `dialect`'s shipped registry.
pub fn procedure_escape(source: &str, dialect: &str, name: &str) -> ProcEscapeSummary {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let module = lower_to_ir(source, registry.facts());
    let procedure = module
        .procedures
        .get(&fixture_id(&module.procedures, name))
        .expect("authored fixture body");
    analyse_script_with_registry(&procedure.body, procedure.params.clone(), registry.facts())
}

/// The flow-sensitive (CFG + SSA) escape result of `source`'s top level, from
/// the compilation unit `dialect`'s shipped registry builds.
pub fn cfg_top_level_escape(source: &str, dialect: &str) -> CfgEscapeResult {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let unit = CompilationUnit::build_for(source, registry.facts(), false);
    analyse_cfg_function_with_registry(
        &unit.top_level.cfg,
        &unit.top_level.ssa,
        std::iter::empty::<String>(),
        registry.facts(),
    )
}

/// The flow-sensitive escape result of procedure `name`'s body in `source`.
pub fn cfg_procedure_escape(source: &str, dialect: &str, name: &str) -> CfgEscapeResult {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let unit = CompilationUnit::build_for(source, registry.facts(), false);
    let params = unit
        .ir_module
        .procedures
        .get(&fixture_id(&unit.ir_module.procedures, name))
        .expect("authored fixture body")
        .params
        .clone();
    let function = unit.function(name).expect("procedure unit");
    analyse_cfg_function_with_registry(&function.cfg, &function.ssa, params, registry.facts())
}

/// True when some SSA version of `name` is tagged `Frame`.
pub fn some_version_is_frame(result: &CfgEscapeResult, name: &str) -> bool {
    result
        .ssa_tags
        .iter()
        .any(|((tagged, _), tag)| tagged == name && *tag == EscapeTag::Frame)
}
