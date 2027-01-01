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
use tcl_cmd_core::CmdError;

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

    /// Append `texts` to the text in `name`, or in its element `key`, without
    /// copying the text. `None`, with nothing changed, as for
    /// [`extend_held_list`](Self::extend_held_list).
    pub(crate) fn extend_held_text(
        &mut self,
        name: &str,
        key: Option<&str>,
        texts: &[Value],
    ) -> Option<Value> {
        let value = self.held_value(name, key)?;
        value.extend_text(texts).then(|| value.clone())
    }

    /// The new value `lset` gives `list`, the one `name` holds: the same value,
    /// changed in place, where the variable alone holds it.
    ///
    /// # Errors
    ///
    /// As [`lset_path`](tcl_cmd_core::list::lset_path), with nothing changed.
    pub(crate) fn lset_held_list(
        &mut self,
        name: Option<&str>,
        mut list: Value,
        indices: &[Value],
        value: Value,
    ) -> Result<Value, CmdError> {
        let release = self.runtime_version();
        let path = tcl_cmd_core::list::lset_path(self, &list, indices, release)?;
        // `list` and the variable, if nothing else holds it.
        if list.handles() == 2
            && let Some(held) = name.and_then(|name| self.held_value(name, None))
            && held.is_same_object(&list)
        {
            drop(list);
            held.set_list_element(&path, value);
            return Ok(held.clone());
        }
        list.set_list_element(&path, value);
        Ok(list)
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

    /// Whether the variable `v` that `setup` sets is still the same object after
    /// a procedure runs `script`.
    fn keeps_the_object(setup: &str, script: &str) -> bool {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.eval_source(&format!("proc p {{}} {{global v w; {script}}}; {setup}"))
            .expect("evaluate");
        let object = |vm: &Vm| vm.var_get("v").expect("v").address();
        let before = object(&vm);
        vm.eval_source("p").expect("evaluate");
        before == object(&vm)
    }

    #[test]
    fn a_value_that_only_the_variable_holds_changes_in_place() {
        for script in [
            "lset v 0 x",
            "lset v 1 0 x",
            "lset v {1 1} x",
            "set c lset; $c v 1 0 x",
        ] {
            assert!(
                keeps_the_object("set v [list a [list b c]]", script),
                "{script}"
            );
            assert!(
                !keeps_the_object("set v [list a [list b c]]; set w $v", script),
                "{script}"
            );
        }
        for script in ["append v x", "append v x y", "set c append; $c v x"] {
            assert!(keeps_the_object("set v a; append v b", script), "{script}");
            assert!(
                !keeps_the_object("set v a; append v b; set w $v", script),
                "{script}"
            );
        }
    }

    /// tclsh raises the same error, but has changed the list by then.
    #[test]
    fn a_refused_lset_leaves_a_constant_as_it_is() {
        let mut vm = Vm::new();
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        vm.eval_source("const c [list a [list b]]; catch {lset c 0 x}; catch {lset c 1 0 x}")
            .expect("evaluate");
        assert_eq!(&*vm.var_get("c").expect("c").to_str(), "a b");
    }
}
