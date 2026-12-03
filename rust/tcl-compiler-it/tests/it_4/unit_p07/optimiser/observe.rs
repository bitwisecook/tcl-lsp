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

//! Public observations for the optimiser tests rewritten from private
//! helpers: one pass, run over a unit the way the production entries run it.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::optimiser::{Optimisation, PassId, run_passes};
use tcl_core_types::DiagCode;

/// The optimisations `pass` proposes for `source` under `dialect`.
pub(crate) fn pass(source: &str, dialect: &str, pass: PassId) -> Vec<Optimisation> {
    let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let cu = CompilationUnit::build_for_profile(source, registry.facts(), false, profile)
        .with_interprocedural(registry.facts(), Some(profile));
    let mut ctx = super::pass_context::build_pass_context(&cu, registry, Some(profile));
    run_passes(&mut ctx, &cu, &[pass]);
    ctx.optimisations
}

/// Whether the code-sinking pass sinks the store of `name` in `source`.
pub(crate) fn sinks(source: &str, name: &str) -> bool {
    pass(source, "tcl8.6", PassId::CodeSinking)
        .iter()
        .any(|o| o.code == DiagCode::O125 && o.message.contains(&format!("'{name}'")))
}

/// The dead-code removals (O108, O109, O126) elimination proposes whose span
/// starts at `command`'s first occurrence in `source`.
pub(crate) fn removes(source: &str, command: &str) -> bool {
    let start = u32::try_from(source.find(command).expect("fixture command")).unwrap();
    pass(source, "tcl8.6", PassId::Elimination).iter().any(|o| {
        matches!(o.code, DiagCode::O108 | DiagCode::O109 | DiagCode::O126)
            && o.span.start() == start
    })
}
