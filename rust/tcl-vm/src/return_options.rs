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

//! Native return preparation over original VM object storage.

use crate::interp::{
    native_numeric_ops::OriginalNumericOps, native_operation_currency::NativeOperationScope,
};
use crate::{Value, Vm};
use tcl_cmd_core::{
    CmdError,
    return_options::{self, ReturnOptionsOps, ReturnOptionsProtocol, ReturnOptionsPurpose},
};
use tcl_native_model::InvocationDialect;
use tcl_registry::special_vars::ErrorVariableDialect;
use tcl_runtime_api::{Code, Completion};
use tcl_syntax::{
    native_string::NativeStringProtocol,
    scalar_getter::{NativeScalarGetterKind, NativeScalarGetterValue},
    value::ValueError,
};

pub(crate) struct NativeReturnOps {
    pub(crate) dialect: InvocationDialect,
    pub(crate) string: NativeStringProtocol,
    protocol: ReturnOptionsProtocol,
    jim_context: Option<std::rc::Rc<crate::value::NativeJimObjectContext>>,
}

impl NativeReturnOps {
    pub(crate) fn for_c(version: tcl_dialect::TclVersion) -> Result<Self, CmdError> {
        let dialect = InvocationDialect::for_version(version);
        let protocol =
            dialect
                .return_options_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "native C return merger",
                ))?;
        Ok(Self {
            dialect,
            string: NativeStringProtocol::C(version),
            protocol,
            jim_context: None,
        })
    }

    pub(crate) fn selected(vm: &Vm) -> Result<(Self, ReturnOptionsProtocol), CmdError> {
        use tcl_native_model::native_return_options::LogicalReturnOptionsProvider;
        let dialect = vm.native_invocation_dialect();
        let actual = dialect.return_options_protocol();
        let protocol = actual
            .or_else(|| {
                dialect.logical_return_options_protocol(
                    LogicalReturnOptionsProvider::Tcl84CoreSimulation,
                )
            })
            .ok_or(ValueError::CommandProtocolUnavailable("return options"))?;
        let string = dialect
            .native_string_protocol()
            .or_else(|| {
                dialect
                    .logical_return_options_protocol(
                        LogicalReturnOptionsProvider::Tcl84CoreSimulation,
                    )
                    .map(|_| NativeStringProtocol::C(tcl_dialect::TclVersion::V8_4))
            })
            .ok_or(ValueError::CommandProtocolUnavailable(
                "return option strings",
            ))?;
        Ok((
            Self {
                dialect,
                string,
                protocol,
                jim_context: if string.is_jim084() {
                    Some(vm.native_jim_object_context()?)
                } else {
                    None
                },
            },
            protocol,
        ))
    }
}

/// Actual return operations checked under the original entered currency.
/// The detached compiler-literal adapter below retains its separate purpose.
pub(crate) struct CheckedNativeReturnOps<'a, 'o> {
    objects: &'o mut NativeReturnOps,
    numeric: OriginalNumericOps<'a>,
}

pub(crate) fn selected_in_original_scope(
    vm: &mut Vm,
    scope: &NativeOperationScope,
) -> Result<(NativeReturnOps, ReturnOptionsProtocol), CmdError> {
    scope.check(vm)?;
    let selected = NativeReturnOps::selected(vm);
    scope.check(vm)?;
    selected
}

pub(crate) fn with_original_return_ops<T>(
    vm: &mut Vm,
    scope: &NativeOperationScope,
    objects: &mut NativeReturnOps,
    operation: impl FnOnce(&mut CheckedNativeReturnOps<'_, '_>) -> Result<T, CmdError>,
) -> Result<T, CmdError> {
    scope.check(vm)?;
    let reached = {
        let numeric = OriginalNumericOps::in_original_scope(vm, scope)?;
        let mut checked = CheckedNativeReturnOps { objects, numeric };
        operation(&mut checked)
    };
    scope.check(vm)?;
    reached
}

impl CheckedNativeReturnOps<'_, '_> {
    pub(crate) fn with_objects<T>(
        &mut self,
        operation: impl FnOnce(&mut NativeReturnOps) -> Result<T, CmdError>,
    ) -> Result<T, CmdError> {
        self.numeric.current()?;
        let reached = operation(self.objects);
        self.numeric.current()?;
        reached
    }

    pub(crate) fn finish_dictionary(
        &mut self,
        root: crate::value::PreparedNativeDictionary,
    ) -> Value {
        tcl_cmd_core::native_return_merge::NativeReturnMergeObjects::finish(self.objects, root)
    }
}

impl ReturnOptionsOps for CheckedNativeReturnOps<'_, '_> {
    type Value = Value;

    fn bytes(&mut self, value: &Value) -> Result<Vec<u8>, CmdError> {
        self.numeric.current()?;
        let reached = self.objects.bytes(value);
        self.numeric.current()?;
        reached
    }

    fn list(&mut self, value: &Value) -> Result<Vec<Value>, CmdError> {
        self.numeric.current()?;
        let reached = self.objects.list(value);
        self.numeric.current()?;
        reached
    }

    fn new_string(&mut self, bytes: &[u8]) -> Value {
        self.objects.new_string(bytes)
    }

    fn integer_probe(&mut self, value: &Value, wide: bool) -> Result<Option<i64>, CmdError> {
        self.numeric.current()?;
        if self
            .objects
            .dialect
            .native_scalar_getter_protocol()
            .is_none()
        {
            let reached = self.objects.integer_probe(value, wide);
            self.numeric.current()?;
            return reached;
        }
        if self.objects.dialect.native_scalar_getter_protocol()
            != self.numeric.dialect().native_scalar_getter_protocol()
        {
            return Err(ValueError::ScalarNumericInputUnavailable.into());
        }
        let selected = if self.objects.string.is_jim084() {
            NativeScalarGetterKind::Long
        } else if wide {
            NativeScalarGetterKind::Wide
        } else {
            NativeScalarGetterKind::Int
        };
        match self.numeric.probe(value, selected)? {
            Ok(NativeScalarGetterValue::Wide(integer)) => Ok(Some(integer)),
            Ok(_) => Err(ValueError::ScalarNumericInputUnavailable.into()),
            Err(_) => Ok(None),
        }
    }

    fn completion_code_cache(&self, value: &Value) -> Option<i32> {
        self.objects.completion_code_cache(value)
    }

    fn adopt_completion_code_cache(
        &mut self,
        value: &Value,
        cache: return_options::CompletionCodeCache,
    ) -> Result<(), CmdError> {
        self.numeric.current()?;
        let reached = self.objects.adopt_completion_code_cache(value, cache);
        self.numeric.current()?;
        reached
    }
}

impl ReturnOptionsOps for NativeReturnOps {
    type Value = Value;
    fn bytes(&mut self, value: &Value) -> Result<Vec<u8>, CmdError> {
        value
            .native_string_bytes(self.string)
            .map(|bytes| bytes.to_vec())
            .map_err(|error| {
                CmdError::from(ValueError::NativeStringAccess(
                    tcl_syntax::raw_string::NativeStringAccessError::Unavailable(error),
                ))
            })
    }
    fn list(&mut self, value: &Value) -> Result<Vec<Value>, CmdError> {
        if let Some(context) = &self.jim_context {
            value.bind_native_jim_context(context)?;
        }
        value
            .native_object_list_elements(self.string)
            .map(|items| items.as_ref().clone())
            .map_err(CmdError::from)
    }
    fn new_string(&mut self, bytes: &[u8]) -> Self::Value {
        Value::new_native_string_bytes(bytes.to_vec())
    }
    fn integer_probe(&mut self, value: &Value, wide: bool) -> Result<Option<i64>, CmdError> {
        if self.dialect.native_scalar_getter_protocol().is_none() {
            use tcl_syntax::logical_numeric_simulation::{
                AuthoredLogicalNumericSimulation, LogicalNumericInputStage,
            };
            let provider = self
                .dialect
                .authored_logical_numeric_simulation(AuthoredLogicalNumericSimulation::Tcl84Core)
                .ok_or(ValueError::ScalarNumericInputUnavailable)?;
            let bytes = self.bytes(value)?;
            return Ok(
                match provider.parse_number(&bytes, LogicalNumericInputStage::Integer) {
                    Ok(tcl_syntax::number::Number::Int(value))
                        if wide || i32::try_from(value).is_ok() =>
                    {
                        Some(value)
                    }
                    _ => None,
                },
            );
        }
        match value.native_scalar_probe(
            self.dialect,
            if wide {
                NativeScalarGetterKind::Wide
            } else {
                NativeScalarGetterKind::Int
            },
        ) {
            Ok(Ok(NativeScalarGetterValue::Wide(integer))) => Ok(Some(integer)),
            Ok(Ok(_)) => Err(ValueError::ScalarNumericInputUnavailable.into()),
            Ok(Err(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    fn completion_code_cache(&self, value: &Value) -> Option<i32> {
        if let Some(protocol) = self.dialect.native_index_lookup_protocol() {
            let table = tcl_native_model::native_return_options::completion_code_table();
            if let Ok(Some(index)) = protocol.cached_index(value.native_index_cache(), &table) {
                return i32::try_from(index).ok();
            }
        }
        match (value.completion_code_cache()?, self.string) {
            (return_options::CompletionCodeCache::Jim(code), NativeStringProtocol::Jim084)
            | (return_options::CompletionCodeCache::TclKeyword(code), NativeStringProtocol::C(_)) => {
                Some(code)
            }
            _ => None,
        }
    }
    fn adopt_completion_code_cache(
        &mut self,
        value: &Value,
        cache: return_options::CompletionCodeCache,
    ) -> Result<(), CmdError> {
        if let return_options::CompletionCodeCache::TclKeyword(code) = cache {
            let protocol = self.dialect.native_index_lookup_protocol().ok_or(
                ValueError::CommandProtocolUnavailable("native completion Index origin"),
            )?;
            let table = tcl_native_model::native_return_options::completion_code_table();
            let index = usize::try_from(code)
                .ok()
                .filter(|index| *index < table.entry_count())
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "native completion Index entry",
                ))?;
            value.install_native_index_cache(table.cache(index), protocol)?;
            return Ok(());
        }

        value
            .adopt_completion_code_cache(cache)
            .map_err(CmdError::from)
    }
}

pub(crate) fn apply(
    vm: &mut Vm,
    args: &[Value],
    purpose: ReturnOptionsPurpose,
) -> Completion<Value> {
    let scope = match NativeOperationScope::enter(vm) {
        Ok(scope) => scope,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let (mut ops, protocol) = match selected_in_original_scope(vm, &scope) {
        Ok(selected) => selected,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let prepared = match with_original_return_ops(vm, &scope, &mut ops, |checked| {
        return_options::prepare_return(checked, protocol, args, purpose)
    }) {
        Ok(prepared) => prepared,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    publish(vm, &mut ops, prepared)
}

fn publish_error_fields(
    vm: &mut Vm,
    scope: &NativeOperationScope,
    ops: &mut NativeReturnOps,
    prepared: &return_options::PreparedReturn<Value>,
) -> Option<Completion<Value>> {
    if ops.protocol == ReturnOptionsProtocol::Jim084 {
        for pair in &prepared.options {
            match pair.name_in(ops.protocol) {
                b"-errorinfo" => vm.jim_errors.stack.adopt_explicit(pair.value.clone()),
                b"-errorcode" => {
                    if let Err(error) = scope.check(vm) {
                        return Some(crate::command::completion_from_cmd_error(vm, error));
                    }
                    let _ = vm.store_original_jim_global_error_code(
                        pair.value.native_lifetime_lease().into_value(),
                    );
                    if let Some(refusal) = vm.refused_completion() {
                        return Some(refusal);
                    }
                    if let Err(error) = scope.check(vm) {
                        return Some(crate::command::completion_from_cmd_error(vm, error));
                    }
                }
                _ => {}
            }
        }
    } else {
        for pair in &prepared.options {
            match pair.name_in(ops.protocol) {
                b"-errorinfo" => match with_original_return_ops(vm, scope, ops, |checked| {
                    checked.bytes(&pair.value)
                }) {
                    Ok(bytes) if !bytes.is_empty() => {
                        vm.seed_error_info_original(&pair.value, &bytes);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        return Some(crate::command::completion_from_cmd_error(vm, error));
                    }
                },
                b"-errorstack" if vm.supports_error_stack() => {
                    match with_original_return_ops(vm, scope, ops, |checked| {
                        checked.list(&pair.value)
                    }) {
                        Ok(parts) => vm.seed_error_stack_parts(&parts),
                        Err(error) => {
                            return Some(crate::command::completion_from_cmd_error(vm, error));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let original = prepared
        .options
        .iter()
        .find(|pair| pair.name_in(ops.protocol) == b"-errorcode");
    let _ = vm.retain_return_error_code(
        original.map(|pair| &pair.value),
        ops.protocol != ReturnOptionsProtocol::Jim084,
    );
    // C8.4's `return -errorcode` stores the global code at once
    // (`Tcl_SetObjErrorCode`), which the first errorInfo frame then keeps
    // (8.4.20: `return -errorcode {A B} -code error y` → `{A B}`).
    if ops.protocol == ReturnOptionsProtocol::Tcl84
        && vm.uses_c84_global_error_info()
        && let Some(pair) = original
    {
        vm.restore_guest_error_code(pair.value.clone());
        if let Some(refusal) = vm.refused_completion() {
            return Some(refusal);
        }
    }
    None
}

pub(crate) fn publish(
    vm: &mut Vm,
    ops: &mut NativeReturnOps,
    prepared: return_options::PreparedReturn<Value>,
) -> Completion<Value> {
    let scope = match NativeOperationScope::enter(vm) {
        Ok(scope) => scope,
        Err(error) => return crate::command::completion_from_cmd_error(vm, error),
    };
    let code = Code::from_int(prepared.code);
    if code == Code::Error
        && let Some(original) = prepared.result.as_ref()
    {
        vm.observe_native_error_result(original);
    }
    if code == Code::Error
        && let Some(refusal) = publish_error_fields(vm, &scope, ops, &prepared)
    {
        return refusal;
    }
    if code == Code::Error
        && vm
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_some()
    {
        vm.mark_native_error_copy();
    }
    let mut options = Vec::with_capacity(prepared.options.len() * 2 + 4);
    options.extend([
        Value::string("-code"),
        Value::int(i64::from(prepared.code)),
        Value::string("-level"),
        Value::int(prepared.level),
    ]);
    for pair in prepared.options {
        // Legacy command grammar recognizes CString names; its completion
        // metadata uses the canonical standard key rather than a custom alias.
        let name = pair.name_in(ops.protocol);
        let key = if name == pair.key_bytes.as_slice() {
            pair.key
        } else {
            Value::from_string_bytes(name)
        };
        options.extend([key, pair.value]);
    }
    if ops.protocol == ReturnOptionsProtocol::Jim084 {
        vm.set_jim_return_state(prepared.code, prepared.level);
    } else {
        vm.set_native_c_return_state(prepared.code, prepared.level);
    }
    let options = Value::list(options);
    vm.retain_native_return_options(&options);
    if let Err(error) = scope.check(vm) {
        return crate::command::completion_from_cmd_error(vm, error);
    }
    Completion::new(
        if prepared.level == 0 {
            code
        } else {
            Code::Return
        },
        prepared.result.unwrap_or_else(Value::empty),
        options,
    )
}
