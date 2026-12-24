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

//! The pure iRules functions in the simulator: each registered as a host
//! command over its shared core (`tcl_cmd_core::irules::call`), the one the
//! registry's direct route runs, under the mock name
//! `::itest::cmd::register_all` looks for — so it takes the place of the
//! generated stub that returns the empty string. An input the core does not
//! model (one outside F5's published reference) falls back to that stub.

use std::rc::Rc;

use tcl_cmd_core::irules::{self, Output};
use tcl_vm::{Code, Completion, NativeCommand, Value, Vm};

/// One pure function as a host command.
struct PureFunction {
    command: &'static str,
    mock: String,
}

impl NativeCommand for PureFunction {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        let reached = vm.with_original_operand_projection(|vm, original| {
            let mut texts = Vec::with_capacity(args.len());
            for arg in args {
                texts.push(vm.original_operand_strict_string(original, arg)?);
            }
            let words: Vec<&str> = texts.iter().map(String::as_str).collect();
            let value = match irules::call(self.command, &words) {
                Ok(Output::Text(text)) => Value::string(text),
                Ok(Output::Int(value)) => Value::int(value),
                Ok(Output::Bytes(bytes)) => match vm.byte_array_result(
                    Rc::from(bytes),
                    Some(tcl_native_model::native_string_materialization::LogicalStringProvider::Tcl84CoreSimulation),
                ) {
                    Ok(value) => value,
                    Err(error) => return Ok(refuse_value_access(vm, &error)),
                },
                Err(irules::Unmodelled) => return self.stub_using(vm, args, original),
            };
            vm.check_original_operand_projection(original)?;
            Ok(Completion::new(Code::Ok, value, Value::empty()))
        });
        reached.unwrap_or_else(|error| original_completion(vm, error))
    }
}

fn original_completion(vm: &mut Vm, error: tcl_vm::TclError) -> Completion<Value> {
    match error.into_completion() {
        Ok(guest) => guest,
        Err(failure) => vm.refuse_tcl_host_failure(failure),
    }
}

/// The reference core is a Unicode API. Its input and binary-producer failures
/// are operational host refusals, independently of guest Tcl completion.
fn refuse_value_access(vm: &mut Vm, error: &tcl_syntax::value::ValueError) -> Completion<Value> {
    match error.native_access_refusal() {
        Some(refusal) => vm.refuse_tcl_host_failure(tcl_vm::TclHostFailure::ValueAccess(refusal)),
        None => vm.refuse_host_command(error.to_string()),
    }
}

impl PureFunction {
    fn stub_using(
        &self,
        vm: &mut Vm,
        args: &[Value],
        operation: &tcl_vm::embed::OriginalOperandProjection,
    ) -> Result<Completion<Value>, tcl_vm::TclError> {
        let table = format!("::itest::cmd::_stub_actions({})", self.mock);
        let reached = vm.read_variable(&table);
        vm.check_original_operand_projection(operation)?;
        let action = match reached {
            Ok(original) => {
                let reached = vm.original_operand_list(operation, &original);
                drop(original);
                vm.check_original_operand_projection(operation)?;
                match reached {
                    Ok(action) => Some(action),
                    Err(tcl_vm::TclError::Guest(_)) => None,
                    Err(host) => return Err(host),
                }
            }
            Err(tcl_vm::TclError::Guest(_)) => None,
            Err(host) => return Err(host),
        };
        vm.check_original_operand_projection(operation)?;
        let Some(mut words) = action else {
            return Ok(Completion::new(Code::Ok, Value::empty(), Value::empty()));
        };
        words.extend_from_slice(args);
        let reached = vm.invoke_command("::itest::cmd::_stub", &words);
        let before_cleanup = vm.check_original_operand_projection(operation);
        drop(words);
        vm.check_original_operand_projection(operation)?;
        before_cleanup?;
        Ok(reached)
    }
}

struct IpClassMatch;

impl NativeCommand for IpClassMatch {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        let [records, item] = args else {
            return vm.refuse_host_command("IP class match requires records and an item".into());
        };
        let reached = vm.with_original_operand_projection(|vm, original| {
            let item = vm.original_operand_strict_string(original, item)?;
            let records = vm.original_operand_list(original, records)?;
            let Some(operand) = tcl_syntax::irules_address::AddressOperand::parse(&item) else {
                vm.check_original_operand_projection(original)?;
                return Ok(Completion::new(
                    Code::Error,
                    Value::string("bad IP network address format"),
                    Value::empty(),
                ));
            };
            let mut matched = false;
            for key in records.iter().step_by(2) {
                let key = vm.original_operand_strict_string(original, key)?;
                if bigip_conf::value::Network::try_parse(&key)
                    .is_some_and(|network| network.contains_addr(operand.address))
                {
                    matched = true;
                    break;
                }
            }
            vm.check_original_operand_projection(original)?;
            Ok(Completion::new(
                Code::Ok,
                Value::int(i64::from(matched)),
                Value::empty(),
            ))
        });
        reached.unwrap_or_else(|error| original_completion(vm, error))
    }
}

/// Register every pure function the shared cores run, under its mock name,
/// before `::orch::init` registers the commands.
pub(crate) fn register(vm: &mut Vm) {
    vm.register_native_command("::tmm::_ip_class_match", Rc::new(IpClassMatch));
    for &command in irules::COMMANDS {
        let Some(publication) =
            tcl_registry::simulator_mock_name::SimulatorMockName::for_label(command)
        else {
            continue;
        };
        let mock = publication.suffix().to_owned();
        let name = publication.command_address();
        vm.register_native_command(&name, Rc::new(PureFunction { command, mock }));
    }
}
