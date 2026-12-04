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

//! Symbolic versions for binding's original read advice at a diagnostic
//! boundary. The advice record decides whether the boundary statement still
//! issues it; this owner reads the version that reaches the boundary.

use super::{SsaFunction, Symbol, Version};
use tcl_binding::command_binding::DiagnosticReadAdvice;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_registry::facts::FactView;

/// The existing symbolic value an issued read advice names at a diagnostic
/// boundary, conditional on the declaration-local name keeping that value.
/// No SSA definition, use, physical address or executable dependency is added.
pub trait DiagnosticVersion {
    /// The symbol and version the advice names at statement `index` of `block`,
    /// when the name still holds that value there.
    fn diagnostic_version(
        &self,
        ssa: &SsaFunction,
        block: BlockId,
        index: usize,
        registry: FactView<'_>,
    ) -> Option<(Symbol, Version)>;
}

impl<A: DiagnosticReadAdvice + ?Sized> DiagnosticVersion for A {
    fn diagnostic_version(
        &self,
        ssa: &SsaFunction,
        block: BlockId,
        index: usize,
        registry: FactView<'_>,
    ) -> Option<(Symbol, Version)> {
        let tokens = ssa
            .point_contexts
            .as_ref()?
            .source_tokens_at(block, index)?;
        self.issued_at(tokens, registry).then_some(())?;
        symbolic_version(ssa, block, index, self.diagnostic_name())
    }
}

/// The version of `name` reaching statement `index` of `block`, or the
/// block's exit when `index` is `usize::MAX`.
pub(crate) fn symbolic_version(
    ssa: &SsaFunction,
    block: BlockId,
    index: usize,
    name: &str,
) -> Option<(Symbol, Version)> {
    let symbol = ssa.cell_symbol(name)?;
    let block = ssa.blocks.get(&block)?;
    let version = if index == usize::MAX {
        block.exit_versions.get(&symbol).copied()?
    } else {
        block.statements.get(index)?;
        block.statements[..index]
            .iter()
            .rev()
            .find_map(|statement| statement.defs.get(&symbol).copied())
            .or_else(|| block.entry_versions.get(&symbol).copied())?
    };
    Some((symbol, version))
}
