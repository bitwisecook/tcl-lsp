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

//! Normal-edge parent command installation by the selected interpreter factory.

use super::{MayBinding, ModuleCommandBindings, ResolvedCommandTarget};
use tcl_names::command::BindingKind;

impl ModuleCommandBindings {
    pub(super) fn retain_created_interpreter_command(
        &mut self,
        transition: &tcl_registry::InterpreterTransition,
        declaration: u32,
    ) {
        let Some(name) = self
            .baseline
            .dialect
            .and_then(|dialect| transition.created_parent_command(dialect))
        else {
            return;
        };
        let Some(slot) = super::qualify_execution_name(
            &crate::ir_helpers::ExecutionNamespace::exact("::"),
            &name,
        ) else {
            return;
        };
        self.install(
            slot.clone(),
            MayBinding::Target(ResolvedCommandTarget {
                command: slot,
                prepended: Vec::new(),
                registry_backed: false,
                kind: BindingKind::Command,
                implementation_generation: declaration,
                implementation_allocation: None,
                terminal: true,
                target_lookup: tcl_registry::AliasTargetLookup::Global,
                token: None,
            }),
        );
    }
}
