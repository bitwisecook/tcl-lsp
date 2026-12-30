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
//! Copying one namespace's procedures and variables into another, for `oo::copy`.

use super::super::{VarBinding, VarTableOwner, VarTraceCell, Vm};
use crate::command::Command;
use crate::value::Value;
use crate::vars::{VarState, VarTable};
use std::collections::BTreeSet;
use tcl_runtime_api::{Completion, Namespaces, NsId, VarId};

impl Vm {
    /// Define every procedure of `source`, imported ones included, in `target`.
    pub(crate) fn copy_namespace_procedures(&mut self, source: NsId, target: NsId) {
        let mut procedures: Vec<_> = self
            .commands
            .iter()
            .filter_map(|(key, command)| {
                let Command::Proc(procedure) = command else {
                    return None;
                };
                let slot = self.command_slot(key)?;
                (slot.namespace == source).then(|| (slot.simple, procedure.clone()))
            })
            .collect();
        procedures.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        let path = self.namespace_path_for_token(target);
        let holder = Namespaces::name_bytes(self, target);
        for (simple, procedure) in procedures {
            let mut definition = (*procedure.declaration()).clone();
            let name = tcl_syntax::naming::rooted_member_key_bytes(&holder, simple.as_bytes());
            let name = String::from_utf8_lossy(&name).into_owned();
            tcl_syntax::naming::unroot_rooted_key(&name)
                .unwrap_or(&name)
                .clone_into(&mut definition.name);
            definition.command_ns_id = target;
            definition.simple_name = simple;
            definition.execution_namespace = crate::interp::ProcedureNamespace::Resolved {
                path: path.clone(),
                token: target,
            };
            definition.native_resources = std::rc::Rc::default();
            definition.body = None;
            self.define_proc_binding(definition);
        }
    }

    /// Give `target` the variables of `source` whose names it does not have:
    /// values are copied, links lead to the same variable, and constants stay
    /// constant. Read traces of the source run and can add more variables.
    pub(crate) fn copy_namespace_variables(
        &mut self,
        source: NsId,
        target: NsId,
    ) -> Result<(), Completion<Value>> {
        let mut seen = BTreeSet::new();
        loop {
            let variables: Vec<_> = self
                .var_table(VarTableOwner::Namespace(source))
                .map_or_else(Vec::new, |table| {
                    table
                        .iter()
                        .filter(|(name, _)| !seen.contains(*name))
                        .map(|(name, id)| (name.clone(), *id))
                        .collect()
                });
            if variables.is_empty() {
                return Ok(());
            }
            for (name, original) in variables {
                seen.insert(name.clone());
                let binding = VarBinding {
                    owner: VarTableOwner::Namespace(target),
                    name,
                };
                if self.raw_variable_binding(&binding).is_none() {
                    self.copy_namespace_variable(original, &binding)?;
                }
            }
        }
    }

    fn copy_namespace_variable(
        &mut self,
        original: VarId,
        binding: &VarBinding,
    ) -> Result<(), Completion<Value>> {
        let name = binding.name.as_bytes();
        let state = match self
            .var_arena
            .get(original)
            .map(crate::vars::VarCell::state)
        {
            Some(VarState::Scalar(_)) => {
                let cell = VarTraceCell {
                    id: Some(original),
                    array: None,
                    elem: None,
                };
                self.variable_trace_guest_or_unwind(|vm| {
                    vm.fire_var_traces_from_cell_bytes(name, "read", None, None, Some(cell))
                })?;
                let value = self.read_resolved_cell(original);
                // The read trace can also delete the namespace of the copy.
                let live = self.var_table(binding.owner).is_some();
                let Some(value) = value.filter(|_| live) else {
                    return Err(self.copied_variable_missing(name, None));
                };
                VarState::Scalar(value)
            }
            Some(VarState::Array(_)) => VarState::Array(VarTable::new()),
            Some(VarState::Link(linked)) => {
                let linked = *linked;
                let _ = self
                    .bind_variable_link(binding, super::super::VariableLinkTarget::Cell(linked));
                return Ok(());
            }
            _ => VarState::Undefined,
        };
        let Some(copy) = self.bind_new_var(binding, state) else {
            return Ok(());
        };
        self.var_arena.mark_namespace_declared(copy);
        if self.const_vars.contains(&original) {
            self.const_vars.insert(copy);
        }
        self.copy_array_elements(original, copy, name)
    }

    fn is_array_cell(&self, id: VarId) -> bool {
        self.var_arena
            .get(id)
            .is_some_and(|cell| matches!(cell.state(), VarState::Array(_)))
    }

    /// The error for a variable that its own read trace removed.
    fn copied_variable_missing(
        &mut self,
        name: &[u8],
        element: Option<&[u8]>,
    ) -> Completion<Value> {
        self.variable_access_error_at(
            "read",
            tcl_syntax::naming::NativeVariableInputForm::Separate {
                root: name,
                element,
            },
            "no such variable",
            tcl_syntax::naming::NativeVariableFailureSite::ValueRead,
        )
    }

    fn copy_array_elements(
        &mut self,
        original: VarId,
        copy: VarId,
        name: &[u8],
    ) -> Result<(), Completion<Value>> {
        let elements: Vec<_> = match self
            .var_arena
            .get(original)
            .map(crate::vars::VarCell::state)
        {
            Some(VarState::Array(table)) => {
                table.iter().map(|(key, id)| (key.clone(), *id)).collect()
            }
            _ => return Ok(()),
        };
        for (key, element) in elements {
            let cell = VarTraceCell {
                id: Some(element),
                array: Some(original),
                elem: Some(key.clone()),
            };
            let read = self.variable_trace_guest_or_unwind(|vm| {
                vm.fire_elem_traces_from_cell_bytes(name, key.as_bytes(), "read", Some(cell))
            });
            if let Err(failure) = read {
                // An element whose read trace fails stays behind.
                if !self.is_array_cell(original) || self.refused_completion().is_some() {
                    return Err(failure);
                }
                self.publish_swallowed_trace_error();
                continue;
            }
            let Some(value) = self.read_resolved_cell(element) else {
                if self.is_array_cell(original) {
                    continue;
                }
                return Err(self.copied_variable_missing(name, Some(key.as_bytes())));
            };
            let element = self
                .var_arena
                .alloc_element(VarState::Scalar(value), copy, key.clone());
            if let Some(element) = element {
                self.var_arena.array_insert(copy, key, element);
                self.var_arena.bind(element);
            }
        }
        Ok(())
    }
}
