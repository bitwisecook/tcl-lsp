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

//! The original direct child body a Logical frame invocation names, lowered
//! under its unchanged Module owner for the frame-effect scans.

use tcl_binding::command_binding::ir::{CommandTokens, Module, Script};
use tcl_binding::registry_invocation::OriginalLogicalFrameInvocation;
use tcl_registry::facts::FactView;

pub(crate) trait LogicalFrameSourceBody {
    /// Original direct child only. A captured or materialized script cannot
    /// borrow another command's child source or a selected execution frame.
    fn source_body(
        &self,
        module: &Module,
        registry: FactView<'_>,
        tokens: &CommandTokens,
        argument: usize,
    ) -> Option<Script>;
}

impl LogicalFrameSourceBody for OriginalLogicalFrameInvocation {
    fn source_body(
        &self,
        module: &Module,
        registry: FactView<'_>,
        tokens: &CommandTokens,
        argument: usize,
    ) -> Option<Script> {
        self.literal(argument)?;
        let written = self.written_argument(argument)?;
        crate::lowering::Lowerer::original_logical_body_for_module(
            module, registry, tokens, written,
        )
    }
}
