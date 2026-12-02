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

//! Original Jim info inventory scopes and selections, independent of the
//! installed info member table.

/// Whether the original Jim invocation allows current namespace forwarding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeJimInfoScope {
    /// Ordinary info dispatch may invoke the current multiword namespace helper.
    NamespaceAware,
    /// The original exact -nons option selects the direct core table operation.
    DirectCore,
}

pub use tcl_runtime_api::{NativeJimAliasLookupFailure, NativeJimCommandInventoryKind};

/// A selected inventory operation; no actual table or helper is retained here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeJimCommandInventory {
    /// Enumerate the actual flat table with the original optional pattern.
    Flat {
        /// Relative index in the original member operands, excluding the selector.
        pattern: Option<usize>,
        /// The exact -all option includes table names containing `CString` spaces.
        include_spaces: bool,
    },
    /// Invoke the actual current literal `namespace info` command.
    NamespaceHelper,
    /// The core handler rejects these operands before helper invocation.
    WrongArguments,
}

/// Actual original frame/table mode for Jim variable inventories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeJimVariableInventoryKind {
    /// Active frame, including actual links.
    Vars,
    /// Active non-top frame, excluding actual links.
    Locals,
    /// Actual top-frame table, independently of caller namespace.
    Globals,
}
impl NativeJimVariableInventoryKind {
    /// The selected original worker ignores links only for locals.
    #[must_use]
    pub const fn includes_links(self) -> bool {
        !matches!(self, Self::Locals)
    }
    /// The globals worker selects the actual top-frame variable table.
    #[must_use]
    pub const fn uses_global_table(self) -> bool {
        matches!(self, Self::Globals)
    }
}

impl NativeJimInfoScope {
    /// The private namespace-info helper is considered only outside exact -nons.
    /// The caller must reach the genuine namespace getter before this decision.
    #[must_use]
    pub fn variable_inventory_uses_helper(
        self,
        actual_namespace: &[u8],
        pattern: Option<&[u8]>,
    ) -> bool {
        self == Self::NamespaceAware
            && (!actual_namespace.is_empty()
                || pattern.is_some_and(tcl_syntax::naming::is_absolute_bytes))
    }
    /// Exact -nons skips the namespace stage, independently of invocation head.
    #[must_use]
    pub const fn variable_inventory_reads_namespace(self) -> bool {
        matches!(self, Self::NamespaceAware)
    }
    /// Select the original inventory grammar and namespace-helper boundary.
    /// Current namespace bytes must come from the actual retained frame object.
    /// A rooted invocation head is independent of the exact -nons option.
    #[must_use]
    pub fn command_inventory(
        self,
        operand_count: usize,
        first_operand: Option<&[u8]>,
        actual_namespace: &[u8],
    ) -> NativeJimCommandInventory {
        if let Some(selected) = self.command_inventory_preflight(operand_count, first_operand) {
            return selected;
        }
        let rooted_single =
            operand_count == 1 && first_operand.is_some_and(tcl_syntax::naming::is_absolute_bytes);
        if !actual_namespace.is_empty() || rooted_single {
            NativeJimCommandInventory::NamespaceHelper
        } else {
            flat_inventory(operand_count, first_operand)
        }
    }

    /// Decide the core option/arity and exact -nons cases without namespace bytes.
    /// `None` requires the actual namespace getter before the helper decision;
    /// it supplies no namespace, callable or execution authority.
    #[must_use]
    pub fn command_inventory_preflight(
        self,
        operand_count: usize,
        first_operand: Option<&[u8]>,
    ) -> Option<NativeJimCommandInventory> {
        let include_spaces =
            first_operand.is_some_and(|word| tcl_core_types::c_string_extent(word) == b"-all");
        if operand_count > usize::from(include_spaces) + 1 {
            return Some(NativeJimCommandInventory::WrongArguments);
        }
        (self != Self::NamespaceAware).then(|| flat_inventory(operand_count, first_operand))
    }
}

fn flat_inventory(operand_count: usize, first_operand: Option<&[u8]>) -> NativeJimCommandInventory {
    let include_spaces =
        first_operand.is_some_and(|word| tcl_core_types::c_string_extent(word) == b"-all");
    let shift = usize::from(include_spaces);
    NativeJimCommandInventory::Flat {
        pattern: (operand_count == shift + 1).then_some(shift),
        include_spaces,
    }
}

impl NativeJimCommandInventory {
    /// The core inventory handler's own report, after the outer parser accepts
    /// the member. This does not substitute the invocation head for literal info.
    #[must_use]
    pub fn wrong_arguments_message(original_selector: &[u8]) -> Vec<u8> {
        let mut message = b"wrong # args: should be \"info ".to_vec();
        message.extend_from_slice(tcl_core_types::c_string_extent(original_selector));
        message.extend_from_slice(b" ?-all? ?pattern?\"");
        message
    }
}
