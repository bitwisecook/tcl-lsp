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

use super::super::{VarBinding, VarTableOwner, Vm};
use crate::command::Command;
use crate::vars::{VarState, VarTable};
use tcl_runtime_api::{Namespaces, NsId};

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

    /// Give `target` the variables of `source`: values are copied, links lead
    /// to the same variable, and constants stay constant.
    pub(crate) fn copy_namespace_variables(&mut self, source: NsId, target: NsId) {
        let variables: Vec<_> = self
            .var_table(VarTableOwner::Namespace(source))
            .map_or_else(Vec::new, |table| {
                table.iter().map(|(name, id)| (name.clone(), *id)).collect()
            });
        for (name, original) in variables {
            let binding = VarBinding {
                owner: VarTableOwner::Namespace(target),
                name,
            };
            if self.raw_variable_binding(&binding).is_some() {
                continue;
            }
            let declared = self
                .var_arena
                .get(original)
                .is_some_and(crate::vars::VarCell::namespace_declared);
            let (state, elements) = match self
                .var_arena
                .get(original)
                .map(crate::vars::VarCell::state)
            {
                Some(VarState::Scalar(value)) => (VarState::Scalar(value.clone()), Vec::new()),
                Some(VarState::Array(table)) => (
                    VarState::Array(VarTable::new()),
                    table
                        .iter()
                        .filter_map(|(key, id)| match self.var_arena.get(*id)?.state() {
                            VarState::Scalar(value) => Some((key.clone(), value.clone())),
                            _ => None,
                        })
                        .collect(),
                ),
                Some(VarState::Link(linked)) => {
                    let linked = *linked;
                    let _ = self.bind_variable_link(
                        &binding,
                        super::super::VariableLinkTarget::Cell(linked),
                    );
                    continue;
                }
                Some(VarState::Undefined) if declared => (VarState::Undefined, Vec::new()),
                _ => continue,
            };
            let Some(copy) = self.bind_new_var(&binding, state) else {
                continue;
            };
            if declared {
                self.var_arena.mark_namespace_declared(copy);
            }
            if self.const_vars.contains(&original) {
                self.const_vars.insert(copy);
            }
            for (key, value) in elements {
                let element =
                    self.var_arena
                        .alloc_element(VarState::Scalar(value), copy, key.clone());
                if let Some(element) = element {
                    self.var_arena.array_insert(copy, key, element);
                    self.var_arena.bind(element);
                }
            }
        }
    }
}
