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

//! The pass context every production optimiser entry builds
//! (`optimise_unit_raw` and its siblings), assembled from public fields so a
//! test can run one pass the way the pipeline runs it.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::connection_scope::ConnectionScope;
use tcl_compiler::optimiser::PassContext;
use tcl_registry::CommandRegistry;

/// A [`PassContext`] over `cu` wired as the production entries wire it: the
/// registry, the IR module, the module's command mutations and the
/// connection-scoped names.
pub(crate) fn build_pass_context<'a>(
    cu: &'a CompilationUnit,
    registry: &'a CommandRegistry,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> PassContext<'a> {
    let ia = cu.interproc.clone().unwrap_or_default();
    let mut ctx = PassContext::with_dialect(&cu.source, ia, dialect);
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&cu.ir_module);
    ctx.command_mutations.clone_from(&cu.command_mutations);
    ctx.cross_event_vars = cu
        .connection_scope
        .as_ref()
        .map_or_else(Default::default, ConnectionScope::source_names);
    ctx
}
