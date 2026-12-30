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

//! The variables of an object's namespace, as `TclOO`'s methods `variable` and
//! `varname` reach them.

use super::{ROOT_NS, UpvarLinkError, VarBinding, VarId, VarTableOwner, Vm, elem_ref};
use crate::vars::VarState;

impl Vm {
    /// Where the absolute, scalar name `written` belongs, if its namespace
    /// exists.
    fn absolute_variable(&self, written: &str) -> Option<VarBinding> {
        let name = tcl_syntax::naming::written_command_tail(written.as_bytes());
        let name = String::from_utf8_lossy(name).into_owned();
        let mut parent = tcl_syntax::naming::qualifier_segments_owned(written);
        if !name.is_empty() {
            parent.pop();
        }
        // A deleted namespace can still be running a method of its object.
        let current = self.current_ns_id();
        let owner = self
            .namespace_token_at_path(&parent, true)
            .or_else(|| (self.ns_path(current) == parent).then_some(current))?;
        let owner = VarTableOwner::Namespace(owner);
        Some(VarBinding { owner, name })
    }

    /// Link the variable `written` of an object into the running frame.
    pub(crate) fn link_object_variable(
        &mut self,
        local: &str,
        written: &str,
    ) -> Result<(), UpvarLinkError> {
        let target = self
            .absolute_variable(written)
            .and_then(|binding| self.ensure_target_var_at_binding(&binding, None))
            .ok_or(UpvarLinkError::TargetNamespace)?;
        self.var_arena.declare_namespace_variable(target);
        self.install_upvar_link(target, false, local)
    }

    /// The full name of the variable that `written` leads to, across links. It
    /// exists afterwards, unset if it is new.
    ///
    /// # Errors
    ///
    /// Why there can be no such variable.
    pub(crate) fn object_variable_name(&mut self, written: &str) -> Result<String, &'static str> {
        let (base, element) =
            elem_ref(written).map_or((written, None), |(base, key)| (base, Some(key)));
        let binding = self
            .absolute_variable(base)
            .ok_or("parent namespace doesn't exist")?;
        let cell = self
            .ensure_target_var_at_binding(&binding, None)
            .ok_or("parent namespace doesn't exist")?;
        if let Some(key) = element {
            match self.var_arena.get(cell).map(crate::vars::VarCell::state) {
                Some(VarState::Array(_)) => {}
                Some(VarState::Undefined) if self.var_arena.element_parent(cell).is_none() => {
                    let array = VarState::Array(super::VarTable::new());
                    self.var_arena.replace_state(cell, array);
                }
                _ => return Err("variable isn't array"),
            }
            return Ok(format!(
                "{}({key})",
                self.full_variable_name(&binding, cell)
            ));
        }
        if let Some((array, key)) = self.var_arena.element_parent(cell) {
            // Before 9.0 a link to an element reports the link.
            return Ok(if self.runtime_version < tcl_dialect::TclVersion::V9_0 {
                self.binding_name(&binding)
            } else {
                format!("{}({key})", self.full_variable_name(&binding, array))
            });
        }
        self.var_arena.declare_namespace_variable(cell);
        Ok(self.full_variable_name(&binding, cell))
    }

    fn binding_name(&self, binding: &VarBinding) -> String {
        match binding.owner {
            VarTableOwner::Namespace(ROOT_NS) => format!("::{}", binding.name),
            VarTableOwner::Namespace(namespace) => {
                format!("::{}::{}", self.ns_path(namespace).join("::"), binding.name)
            }
            VarTableOwner::Frame(_) => binding.name.clone(),
        }
    }

    /// The name of `cell`, which `binding` leads to.
    fn full_variable_name(&self, binding: &VarBinding, cell: VarId) -> String {
        let frames = (0..self.frames.len()).map(VarTableOwner::Frame);
        let namespaces = self.ns_vars.keys().copied().map(VarTableOwner::Namespace);
        let owners = [binding.owner, VarTableOwner::Namespace(ROOT_NS)]
            .into_iter()
            .chain(namespaces)
            .chain(frames);
        for owner in owners {
            let table = self.var_table(owner);
            let found = table.and_then(|table| table.iter().find(|(_, id)| **id == cell));
            if let Some((name, _)) = found {
                let name = name.clone();
                return self.binding_name(&VarBinding { owner, name });
            }
        }
        self.binding_name(binding)
    }
}
