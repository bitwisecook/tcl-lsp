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

//! Direct native callbacks share the stable-cell variable trace coordinator.

use super::{Completion, GuardDomain, Rc, Value, VarTrace, Vm};
use tcl_runtime_api::native_variable_trace::{
    NativeVariableObserver, NativeVariableTraceOperation, NativeVariableTraceToken,
};

impl Vm {
    /// Register a direct native C callback on the actual cell selected by the original name.
    pub fn add_native_variable_observer(
        &mut self,
        original: &Value,
        operations: &[NativeVariableTraceOperation],
        observer: Rc<dyn NativeVariableObserver<Vm, Error = tcl_cmd_core::CmdError>>,
    ) -> Result<NativeVariableTraceToken, Completion<Value>> {
        let original_names =
            crate::interp::native_name_consumers::OriginalNameConsumerScope::enter(self)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        let reached = (|| {
            if self
                .actual_native_invocation_dialect()
                .native_variable_trace_protocol()
                .is_none()
            {
                return Err(crate::command::completion_from_cmd_error(
                    self,
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "native C variable observer",
                    )
                    .into(),
                ));
            }
            let name = original_names
                .read(self, original)
                .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
            self.ensure_trace_variable_bytes(&name)?;
            let key = self
                .registered_trace_cell_bytes(&name)
                .and_then(|cell| cell.id)
                .ok_or_else(|| {
                    self.refuse_host_command("native observer cell is unavailable".into())
                })?;
            self.next_var_trace_id += 1;
            let id = self.next_var_trace_id;
            let token = NativeVariableTraceToken::new();
            if !self.variable_observers.script_traces.contains_key(&key) {
                self.var_arena.pin(key);
            }
            self.variable_observers
                .script_traces
                .entry(key)
                .or_default()
                .push(VarTrace {
                    id,
                    ops: operations.iter().map(|op| op.as_str().to_owned()).collect(),
                    command: None,
                    native: Some((token.clone(), observer)),
                    old_style: false,
                });
            self.invalidate_guard_domain(GuardDomain::VariableTrace);
            Ok(token)
        })();
        original_names
            .finish(self)
            .map_err(|error| crate::command::completion_from_cmd_error(self, error))?;
        reached
    }
    /// Remove this actual live native row; no variable-name lookup is replayed.
    pub fn remove_native_variable_observer(&mut self, token: &NativeVariableTraceToken) -> bool {
        let found = self
            .variable_observers
            .script_traces
            .iter()
            .find_map(|(key, list)| {
                list.iter()
                    .position(|t| {
                        t.native
                            .as_ref()
                            .is_some_and(|(live, _)| live.same_registration(token))
                    })
                    .map(|index| (*key, index))
            });
        let Some((key, index)) = found else {
            return false;
        };
        let list = self
            .variable_observers
            .script_traces
            .get_mut(&key)
            .expect("live native row");
        list.remove(index);
        if list.is_empty() {
            self.variable_observers.script_traces.remove(&key);
            self.var_arena.unpin(key);
            if let Some((parent, element)) = self
                .var_arena
                .element_parent(key)
                .map(|(parent, key)| (parent, key.to_owned()))
            {
                self.discard_undefined_array_shell(parent, &element, key);
            }
        }
        self.invalidate_guard_domain(GuardDomain::VariableTrace);
        true
    }
}
