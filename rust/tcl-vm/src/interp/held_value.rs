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

//! Changing the value that a variable alone holds in place, as C Tcl changes an
//! unshared `Tcl_Obj`.

use super::{Vm, elem_ref};
use crate::value::Value;
use crate::vars::{VarCell, VarState};

impl Vm {
    /// Append `items` to the list in `name`, or in its element `key`, without
    /// copying the list. `None`, with nothing changed, where the value is
    /// shared or no list yet, or where the store needs a check or a trace.
    pub(crate) fn extend_held_list(
        &mut self,
        name: &str,
        key: Option<&str>,
        items: &[Value],
    ) -> Option<Value> {
        let value = self.held_value(name, key)?;
        value.extend_list(items).then(|| value.clone())
    }

    /// The value of `name`, or of its element `key`, for a change in place.
    /// `None` where a store needs a check or a trace, or without a value.
    pub(crate) fn held_value(&mut self, name: &str, key: Option<&str>) -> Option<&mut Value> {
        let (name, key) = match key {
            Some(_) => (name, key),
            None => elem_ref(name).map_or((name, None), |(base, key)| (base, Some(key))),
        };
        if self.var_trace_may_fire(name) {
            return None;
        }
        let level = self.current_level();
        if self.store_confined(name, level) {
            return None;
        }
        let resolved = self.resolve_var_from(name, level)?;
        let id = match key {
            None => resolved.id?,
            Some(key) => {
                let array = self.var_arena.get(resolved.base_id?)?;
                let VarState::Array(elements) = array.state() else {
                    return None;
                };
                self.var_arena.resolve(*elements.get(key)?)?
            }
        };
        if self.const_vars.contains(&id) || !self.var_arena.element_is_attached(id) {
            return None;
        }
        self.var_arena.get_mut(id).and_then(VarCell::scalar_mut)
    }
}
