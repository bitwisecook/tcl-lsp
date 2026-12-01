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

//! Jim switch keeps original argument and current case-list member headers.
use crate::{
    interp::{Vm, ok},
    value::Value,
};
use tcl_cmd_core::{
    CmdError,
    native_jim_switch::{self, Failure, Immediate, NativeJimSwitchObjects, Selection},
};
use tcl_runtime_api::Completion;
use tcl_syntax::{
    native_string::NativeStringProtocol,
    raw_string::{NativeStringAccessError, RawString},
    value::ValueError,
};
static IMMEDIATES: &[&str] = &["default", "-"];
impl NativeJimSwitchObjects for Vm {
    type Value = Value;
    type Callback = Completion<Value>;
    fn switch_bytes(&mut self, value: &Value) -> Result<Vec<u8>, CmdError> {
        value
            .native_string_bytes(NativeStringProtocol::Jim084)
            .map(|bytes| bytes.to_vec())
            .map_err(|error| NativeStringAccessError::Unavailable(error).into())
    }
    fn switch_borrow(&self, value: &Value) -> Value {
        value.native_lifetime_lease().into_value()
    }
    fn switch_list_length(&mut self, value: &Value) -> Result<usize, CmdError> {
        Ok(self
            .native_object_list_elements_in(value, NativeStringProtocol::Jim084)?
            .elements()?
            .len())
    }
    fn switch_list_member(&mut self, value: &Value, index: usize) -> Result<Value, CmdError> {
        let items = self.native_object_list_elements_in(value, NativeStringProtocol::Jim084)?;
        let elements = items.elements()?;
        elements
            .get(index)
            .map(|value| value.native_lifetime_lease().into_value())
            .ok_or_else(|| {
                ValueError::CommandProtocolUnavailable("Jim switch current List member").into()
            })
    }
    fn switch_immediate(&mut self, value: &Value, immediate: Immediate) -> Result<bool, CmdError> {
        let table =
            tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
                IMMEDIATES,
            );
        self.native_jim_compare_immediate_checked(
            value,
            &table,
            match immediate {
                Immediate::Default => 0,
                Immediate::Dash => 1,
            },
        )
        .map_err(Into::into)
    }
    fn switch_equal(&mut self, subject: &Value, pattern: &Value) -> Result<bool, CmdError> {
        if subject.native_object_identity() == pattern.native_object_identity() {
            return Ok(true);
        }
        Ok(self.switch_bytes(subject)? == self.switch_bytes(pattern)?)
    }
    fn switch_glob(&mut self, pattern: &Value, subject: &Value) -> Result<bool, CmdError> {
        let pattern = RawString::from_bytes(self.switch_bytes(pattern)?);
        let subject = RawString::from_bytes(self.switch_bytes(subject)?);
        subject.jim084_matches(&pattern, false).map_err(Into::into)
    }
    fn switch_callback_code(&self, callback: &Completion<Value>) -> i32 {
        i32::try_from(callback.code.as_int()).expect("native callback completion code")
    }
    fn switch_negative_match(&mut self, code: i32) -> Completion<Value> {
        match self.with_native_interp_result(|value| value.native_lifetime_lease().into_value()) {
            Ok(value) => {
                Completion::new(tcl_runtime_api::Code::from_int(code), value, Value::empty())
            }
            Err(error) => crate::command::completion_from_cmd_error(self, error.into()),
        }
    }
    fn switch_command(
        &mut self,
        command: Option<&Value>,
        pattern: &Value,
        subject: &Value,
        option_end: bool,
    ) -> Result<i64, Completion<Value>> {
        let head;
        let original = if let Some(command) = command {
            command
        } else {
            head =
                Value::new_native_string_bytes(b"regexp".as_slice()).into_native_unowned_lifetime();
            &head
        };
        crate::cmd_regexp::invoke_jim_match_command(
            self, original, pattern, subject, false, option_end,
        )
    }
}
pub(super) fn invoke(
    vm: &mut Vm,
    args: &[Value],
    protocol: tcl_native_model::native_jim_switch::NativeJimSwitchProtocol,
) -> Completion<Value> {
    let selection = match native_jim_switch::select(vm, protocol, args) {
        Ok(selection) => selection,
        Err(Failure::Command(error)) => {
            return crate::command::completion_from_cmd_error(vm, error);
        }
        Err(Failure::Callback(completion)) => return completion,
    };
    if let Err(error) = vm.reset_native_jim_result() {
        return crate::command::completion_from_cmd_error(vm, error.into());
    }
    match selection {
        Selection::Empty => {
            match vm.with_native_interp_result(|value| value.native_lifetime_lease().into_value()) {
                Ok(value) => ok(value),
                Err(error) => crate::command::completion_from_cmd_error(vm, error.into()),
            }
        }
        Selection::Body(body) => match vm.eval_original_script_value(
            &body,
            tcl_native_model::native_eval_object::EvalObjectPurpose::ControlBody,
            None,
        ) {
            Ok(completion) => completion,
            Err(error) => crate::command::completion_from_tcl_error(vm, error),
        },
    }
}
