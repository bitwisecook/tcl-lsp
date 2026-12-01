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

//! Metadata-only selector layout for separately callable ensemble workers.

use super::CodegenCtx;

impl CodegenCtx<'_> {
    pub(super) fn with_native_hook_operands<T>(
        &mut self,
        command: &str,
        arguments: &[(String, bool)],
        emit: impl FnOnce(&mut Self, &[(String, bool)]) -> T,
    ) -> T {
        // A statement hook already scoped this layout before its inline bridge.
        if self.native_hook_layout.is_some() {
            return emit(self, arguments);
        }
        let prefix = self
            .invocation_tokens
            .as_deref()
            .and_then(|tokens| {
                tcl_compiler::registry_invocation::admitted_native_compiler_invocation(
                    self.registry,
                    None,
                    tokens,
                )
                .map(|invocation| invocation.hook_operand_prefix())
            })
            .unwrap_or(&[]);
        if prefix.is_empty() {
            // Quoting belongs to the frozen operands even when this worker
            // adds no selector. Value-position bridges share the statement
            // emitter and must not inherit another command's bracing flags.
            let previous_bracing = std::mem::replace(
                &mut self.cmd_arg_braced,
                arguments.iter().map(|(_, braced)| *braced).collect(),
            );
            let result = emit(self, arguments);
            self.cmd_arg_braced = previous_bracing;
            return result;
        }
        let mut logical = prefix
            .iter()
            .map(|selector| ((*selector).to_owned(), true))
            .collect::<Vec<_>>();
        logical.extend_from_slice(arguments);
        let previous = self
            .native_hook_layout
            .replace((command.to_owned(), prefix.len()));
        let previous_bracing = std::mem::replace(
            &mut self.cmd_arg_braced,
            logical.iter().map(|(_, braced)| *braced).collect(),
        );
        let result = emit(self, &logical);
        self.cmd_arg_braced = previous_bracing;
        self.native_hook_layout = previous;
        result
    }

    pub(super) fn original_hook_argument(&self, logical: usize) -> Option<usize> {
        logical.checked_sub(
            self.native_hook_layout
                .as_ref()
                .map_or(0, |(_, count)| *count),
        )
    }

    pub(super) fn original_hook_operands<'a>(
        &self,
        command: &str,
        arguments: &'a [(String, bool)],
    ) -> &'a [(String, bool)] {
        if let Some((original, count)) = &self.native_hook_layout
            && original == command
        {
            return arguments.get(*count..).unwrap_or(&[]);
        }
        arguments
    }
}
