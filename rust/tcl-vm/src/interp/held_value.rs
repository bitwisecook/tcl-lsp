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

use super::{VarId, Vm, elem_ref};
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
        if self.carries_traces(id)
            || self.const_vars.contains(&id)
            || !self.var_arena.element_is_attached(id)
        {
            return None;
        }
        self.var_arena.get_mut(id).and_then(VarCell::scalar_mut)
    }

    /// Whether the variable `id`, or the array it is an element of, has a trace.
    fn carries_traces(&self, id: VarId) -> bool {
        !self.var_traces.is_empty()
            && (self.var_traces.contains_key(&id)
                || self
                    .var_arena
                    .element_parent(id)
                    .is_some_and(|(array, _)| self.var_traces.contains_key(&array)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::compile_service::BytecodeCompileService;

    /// The value is in reach for a change in place, whatever else is traced.
    #[test]
    fn only_a_trace_on_the_variable_itself_keeps_its_value_out_of_reach() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.eval_source(
            "set l {1 2}; set a(k) 1; set a(t) 1; set b(k) 1; set q 1; \
             upvar 0 b(k) linked q alias; \
             foreach v {q a(t) b} {trace add variable $v write list}",
        )
        .expect("evaluate");
        for (name, key) in [("l", None), ("a", Some("k")), ("a(k)", None)] {
            assert!(vm.held_value(name, key).is_some(), "{name} {key:?}");
        }
        for (name, key) in [
            ("q", None),
            ("alias", None),
            ("a", Some("t")),
            ("b", Some("k")),
            ("linked", None),
        ] {
            assert!(vm.held_value(name, key).is_none(), "{name} {key:?}");
        }
    }
}
