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

//! Actual Jim Index conversion on the VM's original headers.
use crate::{
    interp::{
        Vm, native_numeric_ops::OriginalNumericOps, native_operation_currency::NativeOperationScope,
    },
    value::{NativeObjectLifetimeLease, Value},
};
use std::rc::Rc;
use tcl_cmd_core::{
    CmdError,
    index::NativeIndexOps,
    native_jim_index::{self, NativeJimIndexObjects},
};
use tcl_syntax::{
    native_jim_index::{JimIndex, JimIndexExpression},
    native_string::NativeStringProtocol,
    value::ValueError,
};

/// Allocation-only selected key transport; native ownership is never Rc key copies.
#[derive(Clone)]
pub struct VmIndexKey(Rc<VmIndexKeyState>);
struct VmIndexKeyState {
    value: Value,
    created: std::cell::Cell<bool>,
    result: std::cell::RefCell<Option<Value>>,
}
impl Drop for VmIndexKeyState {
    fn drop(&mut self) {
        if self.created.get() {
            self.value.retire_unowned_native_header();
        }
    }
}
impl VmIndexKey {
    fn held(value: Value) -> Self {
        Self(Rc::new(VmIndexKeyState {
            value: value.native_lifetime_lease().into_value(),
            created: std::cell::Cell::new(false),
            result: std::cell::RefCell::new(Some(value)),
        }))
    }
    fn borrowed(original: &Value) -> Self {
        Self(Rc::new(VmIndexKeyState {
            value: original.native_lifetime_lease().into_value(),
            created: std::cell::Cell::new(false),
            result: std::cell::RefCell::new(None),
        }))
    }
}

/// Memory-only original header retention under the same actual operation.
pub struct VmJimIndexScope {
    operation: NativeOperationScope,
    header: NativeObjectLifetimeLease,
}
/// Currency-only complete indexed command entry; no operand getter authority.
pub struct VmIndexOperation(NativeOperationScope);
impl VmIndexOperation {
    pub(crate) fn original_scope(&self) -> &NativeOperationScope {
        &self.0
    }
}
impl NativeIndexOps for Vm {
    type IndexOperation = VmIndexOperation;
    type IndexBinaryReceipt = Option<crate::value::NativeBinaryStorageReceipt>;
    type IndexKeyOwner = VmIndexKey;
    fn index_borrowed_key(&mut self, original: &Value) -> Result<VmIndexKey, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        scope.check(self)?;
        original.check_native_header()?;
        Ok(VmIndexKey::borrowed(original))
    }
    fn index_created_key(&mut self, created: Value) -> Result<VmIndexKey, CmdError> {
        Ok(VmIndexKey(Rc::new(VmIndexKeyState {
            value: created.into_native_unowned_lifetime(),
            created: std::cell::Cell::new(true),
            result: std::cell::RefCell::new(None),
        })))
    }
    fn index_key_value(owner: &VmIndexKey) -> &Value {
        &owner.0.value
    }
    fn index_key_argument(&mut self, owner: &VmIndexKey) -> Result<Value, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        scope.check(self)?;
        owner.0.value.check_native_header()?;
        Ok(owner.0.value.native_lifetime_lease().into_value())
    }
    fn index_key_result(
        &mut self,
        owner: &VmIndexKey,
        created: bool,
        _ancestor: bool,
    ) -> Result<tcl_cmd_core::index::IndexResult<Value>, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        scope.check(self)?;
        owner.0.value.check_native_header()?;
        // The completed command result acquires its genuine result reference.
        let value = owner.0.value.clone();
        if created {
            owner.0.created.set(false);
        }
        Ok(if created {
            tcl_cmd_core::index::IndexResult::Created(value)
        } else {
            tcl_cmd_core::index::IndexResult::Borrowed(value)
        })
    }
    fn index_hold_key_result(&mut self, owner: &VmIndexKey) -> Result<VmIndexKey, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        scope.check(self)?;
        owner.0.value.check_native_header()?;
        let held = VmIndexKey::borrowed(&owner.0.value);
        *held.0.result.borrow_mut() = Some(owner.0.value.clone());
        Ok(held)
    }
    fn index_finish_held_key_result(
        &mut self,
        held: VmIndexKey,
    ) -> Result<tcl_cmd_core::index::IndexResult<Value>, CmdError> {
        Ok(tcl_cmd_core::index::IndexResult::Detached(
            held.0
                .result
                .borrow_mut()
                .take()
                .expect("selected child result hold"),
        ))
    }

    fn enter_index_operation(&mut self) -> Result<Self::IndexOperation, CmdError> {
        NativeOperationScope::enter(self).map(VmIndexOperation)
    }
    fn check_index_operation(&mut self, original: &Self::IndexOperation) -> Result<(), CmdError> {
        original.0.currency().check(self)
    }
    fn index_integer_result(
        &mut self,
        original: &Self::IndexOperation,
        integer: i64,
    ) -> Result<Value, CmdError> {
        original.0.check(self)?;
        if self.index_c_version() != Some(tcl_dialect::TclVersion::V8_4) {
            return Ok(tcl_syntax::value::ValueOps::new_int(self, integer));
        }
        let numeric = OriginalNumericOps::in_original_scope(self, &original.0)?;
        let dialect = numeric.dialect();
        i32::try_from(integer).map_err(|_| {
            ValueError::CommandProtocolUnavailable("original C84 Index Int result width")
        })?;
        let cache = tcl_syntax::scalar_getter::NativeScalarCache::Tcl84Long(integer);
        let reached = numeric.with_environment(|environment, stage| {
            stage()?;
            let environment = environment.ok_or(ValueError::ScalarNumericInputUnavailable)?;
            let abi = environment
                .c_integer_abi()
                .map_err(|_| ValueError::ScalarNumericInputUnavailable)?;
            stage()?;
            let protocol = dialect
                .native_scalar_getter_protocol()
                .ok_or(ValueError::ScalarNumericInputUnavailable)?;
            protocol
                .validate_cache_abi(&cache, abi.char_bits, abi.int_bytes, abi.long_bytes)
                .map_err(|_| ValueError::ScalarNumericInputUnavailable)?;
            Value::from_native_scalar_cache(cache, None, dialect).map_err(CmdError::from)
        });
        if let Err(first) = &reached {
            numeric.retain_failure(first);
        }
        if let Err(first) = numeric.current() {
            numeric.retain_failure(&first);
            drop(reached);
            let _ = numeric.current();
            return Err(first);
        }
        reached
    }

    fn retain_index_failure(&mut self, error: &CmdError) {
        if let Some(first) = error.native_execution_refusal() {
            self.retain_tcl_host_failure(crate::error::TclHostFailure::Execution(first.clone()));
        }
    }
    fn discard_owned_index_result(&mut self, created: Value) {
        drop(created);
    }

    fn original_c_list_index(
        &mut self,
        list: &Value,
        indices: &[Value],
        path: bool,
    ) -> Result<Option<tcl_cmd_core::index::IndexResult<Value>>, CmdError> {
        if self.index_c_version().is_none() {
            return Ok(None);
        }
        self.original_list_index(list, indices, path).map(|value| {
            Some(tcl_cmd_core::index::IndexResult::ReturnedOwnedTransport(
                value,
            ))
        })
    }
    fn original_c_list_range(
        &mut self,
        list: &Value,
        first: &Value,
        last_index: &Value,
    ) -> Result<Option<tcl_cmd_core::index::IndexResult<Value>>, CmdError> {
        if self.index_c_version().is_none() {
            return Ok(None);
        }
        self.original_list_range(list, first, last_index)
            .map(|value| {
                Some(tcl_cmd_core::index::IndexResult::ReturnedOwnedTransport(
                    value,
                ))
            })
    }
    fn index_c_version(&self) -> Option<tcl_dialect::TclVersion> {
        self.actual_native_string_protocol()
            .and_then(NativeStringProtocol::tcl_version)
    }
    fn original_c_option_path(
        &mut self,
        original: &Value,
        command: tcl_cmd_core::native_option_index::OptionCommand,
        report: bool,
    ) -> Result<Option<Vec<tcl_syntax::native_compiled_index::NativeCompiledListIndex>>, CmdError>
    {
        if self.index_c_version().is_none() {
            return Ok(None);
        }
        tcl_cmd_core::native_option_index::prepare_original(self, original, command, report)
            .map(Some)
    }
    fn original_list_stride(
        &mut self,
        original: &Value,
        command: tcl_cmd_core::native_option_index::OptionCommand,
    ) -> Result<Option<i64>, CmdError> {
        use crate::expr::{
            numeric_command_guest_error, original_numeric_command_ops,
            with_original_numeric_command,
        };
        use tcl_native_model::native_numeric_error::NativeNumericCommandPurpose as Purpose;
        use tcl_syntax::scalar_getter::NativeScalarGetterValue;
        let purpose = match command {
            tcl_cmd_core::native_option_index::OptionCommand::Search => Purpose::ListSearchStride,
            tcl_cmd_core::native_option_index::OptionCommand::Sort => Purpose::ListSortStride,
        };
        with_original_numeric_command(self, CmdError::from, |vm, context| {
            if let Some(authored) = context.authored {
                let reached = original.as_int_with_stages(Some(authored));
                context.current(vm)?;
                let integer =
                    reached.map_err(|error| numeric_command_guest_error(vm, context, error))?;
                return match vm
                    .actual_native_invocation_dialect()
                    .native_numeric_command_protocol(purpose)
                    .and_then(|selected| selected.invalid_list_stride_error(integer))
                {
                    Some(error) => Err(CmdError::with_error_code_bytes(
                        error.message,
                        error.error_code,
                    )),
                    None => Ok(Some(integer)),
                };
            }
            original_numeric_command_ops(vm, context, purpose, |numeric, selected| {
                let reached = numeric.getter(original, selected.getter_kind());
                if let Err(first) = &reached {
                    numeric.retain_failure(first);
                }
                numeric.current_for_value(original)?;
                let NativeScalarGetterValue::Wide(integer) = reached? else {
                    return Err(ValueError::ScalarNumericInputUnavailable.into());
                };
                if let Some(error) = selected.invalid_list_stride_error(integer) {
                    return Err(CmdError::with_error_code_bytes(
                        error.message,
                        error.error_code,
                    ));
                }
                Ok(Some(integer))
            })
        })
    }
    fn original_list_number(
        &mut self,
        original: &Value,
        command: tcl_cmd_core::native_option_index::OptionCommand,
        kind: tcl_cmd_core::index::ListNumericKind,
    ) -> Result<Option<tcl_cmd_core::index::ListNumber>, CmdError> {
        use crate::expr::{
            numeric_command_guest_error, original_numeric_command_ops,
            with_original_numeric_command,
        };
        use tcl_cmd_core::index::{ListNumber, ListNumericKind};
        use tcl_cmd_core::native_option_index::OptionCommand;
        use tcl_native_model::native_numeric_error::NativeNumericCommandPurpose as Purpose;
        use tcl_syntax::scalar_getter::NativeScalarGetterValue;
        let purpose = match (command, kind) {
            (OptionCommand::Search, ListNumericKind::Integer) => Purpose::ListSearchInteger,
            (OptionCommand::Search, ListNumericKind::Real) => Purpose::ListSearchReal,
            (OptionCommand::Sort, ListNumericKind::Integer) => Purpose::ListSortInteger,
            (OptionCommand::Sort, ListNumericKind::Real) => Purpose::ListSortReal,
        };
        with_original_numeric_command(self, CmdError::from, |vm, context| {
            if let Some(authored) = context.authored {
                let reached = match kind {
                    ListNumericKind::Integer => original
                        .as_int_with_stages(Some(authored))
                        .map(ListNumber::Integer),
                    ListNumericKind::Real => original
                        .as_double_with_stages(Some(authored))
                        .map(ListNumber::Real),
                };
                context.current(vm)?;
                return reached
                    .map(Some)
                    .map_err(|error| numeric_command_guest_error(vm, context, error));
            }
            original_numeric_command_ops(vm, context, purpose, |numeric, selected| {
                let reached = numeric.getter(original, selected.getter_kind());
                if let Err(first) = &reached {
                    numeric.retain_failure(first);
                }
                numeric.current_for_value(original)?;
                let number = match reached? {
                    NativeScalarGetterValue::Wide(integer) if kind == ListNumericKind::Integer => {
                        ListNumber::Integer(integer)
                    }
                    NativeScalarGetterValue::Double(real) if kind == ListNumericKind::Real => {
                        ListNumber::Real(real)
                    }
                    _ => return Err(ValueError::ScalarNumericInputUnavailable.into()),
                };
                Ok(Some(number))
            })
        })
    }
    fn index_c84_sort_member_hold(&mut self, original: &Value) -> Result<VmIndexKey, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        scope.check(self)?;
        original.check_native_header()?;
        if self.index_c_version() != Some(tcl_dialect::TclVersion::V8_4) {
            return Err(
                ValueError::CommandProtocolUnavailable("original C84 sort member role").into(),
            );
        }
        let held = VmIndexKey::borrowed(original);
        *held.0.result.borrow_mut() = Some(original.clone());
        Ok(held)
    }
    fn index_sort_copy(&mut self, original: &Value) -> Result<VmIndexKey, CmdError> {
        tcl_cmd_core::native_list_index::NativeListIndexOps::index_list_copy_checked(self, original)
            .map(VmIndexKey::held)
    }
    fn index_sort_duplicate(
        &mut self,
        original: &Value,
        only_shared: bool,
    ) -> Result<VmIndexKey, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &scope)?;
        numeric.current_for_value(original)?;
        if only_shared && !original.native_object_is_shared() {
            return Ok(VmIndexKey::borrowed(original));
        }
        let protocol = numeric.dialect().native_string_protocol().ok_or(
            ValueError::CommandProtocolUnavailable("original sort duplicate issuer"),
        )?;
        let copied = original.duplicate_native_object_checked(
            protocol,
            &mut || numeric.current_for_value(original),
            &mut |value| numeric.string(value, protocol),
            &mut |error| numeric.retain_failure(error),
        )?;
        drop(numeric);
        if protocol.is_jim084() {
            // Jim_DuplicateObj is fresh-zero; Eval/result takes its own hold.
            self.index_created_key(copied)
        } else {
            Ok(VmIndexKey::held(copied))
        }
    }

    fn index_sort_list(&mut self, members: Vec<Value>, held: bool) -> Result<VmIndexKey, CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        scope.check(self)?;
        let protocol = self
            .object_protocol()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original sort List issuer",
            ))?;
        for member in &members {
            member.check_native_header()?;
        }
        let list = Value::native_list_constructor(members, protocol);
        if held {
            Ok(VmIndexKey::held(list))
        } else {
            self.index_created_key(list)
        }
    }
    fn index_sort_append(&mut self, list: &VmIndexKey, members: &[Value]) -> Result<(), CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &scope)?;
        let original = &list.0.value;
        let protocol = numeric.dialect().native_string_protocol().ok_or(
            ValueError::CommandProtocolUnavailable("original sort List append issuer"),
        )?;
        let reached = original.native_list_append_prepared_elements_checked(
            members,
            protocol,
            &mut || numeric.current_for_value(original),
            &mut |value| numeric.string(value, protocol),
        );
        if let Err(first) = &reached {
            numeric.retain_failure(first);
        }
        numeric.current_for_value(original)?;
        reached
    }
    fn index_sort_replace(
        &mut self,
        list: &VmIndexKey,
        first: usize,
        delete: usize,
        members: &[Value],
    ) -> Result<(), CmdError> {
        let scope = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &scope)?;
        let original = &list.0.value;
        let protocol = numeric.dialect().native_string_protocol().ok_or(
            ValueError::CommandProtocolUnavailable("original sort List replacement issuer"),
        )?;
        let reached = original.native_list_replace_prepared_range_checked(
            first,
            delete,
            members,
            protocol,
            &mut || numeric.current_for_value(original),
            &mut |value| numeric.string(value, protocol),
        );
        if let Err(first) = &reached {
            numeric.retain_failure(first);
        }
        numeric.current_for_value(original)?;
        reached
    }
    fn index_jim_sort_selected(&self) -> bool {
        self.actual_native_invocation_dialect()
            .native_scalar_getter_protocol()
            .is_some_and(tcl_syntax::scalar_getter::NativeScalarGetterProtocol::is_jim084)
    }
    fn index_native_sort<E>(
        &mut self,
        indices: &mut [usize],
        compare: &mut impl FnMut(&mut Self, usize, usize) -> Result<core::cmp::Ordering, E>,
    ) -> Result<(), tcl_cmd_core::index::NativeSortError<E>> {
        let host = self.host_rc();
        let environment = host.native_list_sorting_environment().ok_or_else(|| {
            tcl_cmd_core::index::NativeSortError::Operation(CmdError::from(
                ValueError::CommandProtocolUnavailable("original local C list sorting capability"),
            ))
        })?;
        tcl_cmd_core::index::native_sort_with_host(self, environment, indices, compare)
    }
    fn original_c_index(
        &mut self,
        original: &Value,
        length: usize,
    ) -> Result<Option<i64>, CmdError> {
        let end = i64::try_from(length)
            .map_err(|_| ValueError::CommandProtocolUnavailable("original C Index length width"))?
            - 1;
        tcl_cmd_core::native_list_index::original_index(self, original, end, true)
    }
    fn index_c_select_binary(
        &mut self,
        original: &Value,
        version: tcl_dialect::TclVersion,
    ) -> Result<Option<(Option<crate::value::NativeBinaryStorageReceipt>, Rc<[u8]>)>, CmdError>
    {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        original.check_native_header()?;
        if self.index_c_version() != Some(version) {
            return Err(ValueError::CommandProtocolUnavailable(
                "original C binary selection release",
            )
            .into());
        }
        let snapshot = original.native_object_snapshot();
        let tcl_syntax::native_object::NativeObjectCacheSnapshot::ByteArray { bytes, proper } =
            snapshot.cache
        else {
            return Ok(None);
        };
        let eligible = match version {
            tcl_dialect::TclVersion::V8_4 => true,
            tcl_dialect::TclVersion::V8_5 | tcl_dialect::TclVersion::V8_6 => {
                snapshot.resident.is_none()
            }
            tcl_dialect::TclVersion::V9_0 | tcl_dialect::TclVersion::V9_1 => proper,
        };
        if !eligible {
            return Ok(None);
        }
        if original.native_byte_array_protocol() != self.actual_native_string_protocol() {
            return Err(ValueError::CommandProtocolUnavailable(
                "original C binary selection issuer",
            )
            .into());
        }
        Ok(Some((
            (version == tcl_dialect::TclVersion::V8_4)
                .then(|| original.capture_native_binary_storage())
                .transpose()?,
            bytes,
        )))
    }
    fn index_c_instruction_binary(
        &mut self,
        original: &Value,
        version: tcl_dialect::TclVersion,
    ) -> Result<Option<(Option<crate::value::NativeBinaryStorageReceipt>, Rc<[u8]>)>, CmdError>
    {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        if version > tcl_dialect::TclVersion::V8_5 {
            return Err(ValueError::CommandProtocolUnavailable(
                "unselected compiled index captured binary version",
            )
            .into());
        }
        let selected = self.index_c_select_binary(original, version)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        numeric.current_for_value(original)?;
        let Some((_, bytes)) = selected else {
            return Ok(None);
        };
        let receipt = original.capture_native_binary_storage()?;
        numeric.current_for_value(original)?;
        Ok(Some((Some(receipt), bytes)))
    }
    fn index_c_check_binary_storage(
        &mut self,
        original: &Value,
        receipt: &Option<crate::value::NativeBinaryStorageReceipt>,
    ) -> Result<(), CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        numeric.current_for_value(original)?;
        receipt
            .as_ref()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "unselected C84 binary storage receipt",
            ))?
            .check(original)
            .map_err(|error| {
                let error = CmdError::from(error);
                numeric.retain_failure(&error);
                error
            })
    }
    fn index_c_binary_bytes(&mut self, original: &Value) -> Result<Rc<[u8]>, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let dialect = numeric.dialect();
        let protocol = dialect
            .native_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C binary getter issuer",
            ))?;
        let policy =
            dialect
                .binary_data_conversion()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original C binary getter conversion",
                ))?;
        original.as_native_byte_array_checked(
            policy,
            protocol,
            &mut || numeric.current_for_value(original),
            &mut || numeric.string(original, protocol),
        )
    }
    fn index_c_string_storage(
        &mut self,
        original: &Value,
    ) -> Result<tcl_cmd_core::string::NativeCStringStorage, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let protocol = numeric
            .dialect()
            .native_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C String storage issuer",
            ))?;
        original.native_c_string_storage_checked(
            protocol,
            &mut || numeric.current_for_value(original),
            &mut || numeric.string(original, protocol),
        )
    }
    fn index_c_plain_char(
        &mut self,
    ) -> Result<tcl_syntax::native_tcl_utf::NativeCPlainChar, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        if self.index_c_version().is_none() {
            return Err(
                ValueError::CommandProtocolUnavailable("original C String ABI issuer").into(),
            );
        }
        Ok(tcl_runtime_api::native_c_string_abi::supported_backend_plain_char())
    }
    fn index_c_counted_string_result(
        &mut self,
        bytes: Rc<[u8]>,
        count: usize,
    ) -> Result<Value, CmdError> {
        if count != bytes.len() {
            return Err(ValueError::CommandProtocolUnavailable(
                "original counted C String slice extent",
            )
            .into());
        }
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        let protocol = self
            .actual_native_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original counted C String constructor",
            ))?;
        let created = Value::new_native_allocated_string_bytes(bytes.clone());
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let reached = created.native_append_string_checked(
            protocol,
            Some((
                bytes,
                tcl_syntax::native_string::NativeStringStorageIdentity::Allocated,
            )),
            Some(count),
            None,
            &mut || numeric.current_for_value(&created),
        );
        if let Err(error) = reached {
            numeric.retain_failure(&error);
            return Err(error);
        }
        Ok(created)
    }
    fn index_c_unicode_units(&mut self, original: &Value) -> Result<Rc<[u32]>, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let protocol = numeric
            .dialect()
            .native_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C Unicode issuer",
            ))?;
        original.native_unicode_units_checked(
            protocol,
            &mut || numeric.current_for_value(original),
            &mut || numeric.string(original, protocol),
        )
    }
    fn index_c_pure_binary(&mut self, original: &Value) -> Result<Option<Rc<[u8]>>, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        original.check_native_header()?;
        let snapshot = original.native_object_snapshot();
        if let tcl_syntax::native_object::NativeObjectCacheSnapshot::ByteArray {
            bytes,
            proper: true,
        } = snapshot.cache
        {
            if original.native_byte_array_protocol() != self.actual_native_string_protocol() {
                return Err(ValueError::CommandProtocolUnavailable(
                    "original C binary backing issuer",
                )
                .into());
            }
            return Ok(Some(bytes));
        }
        Ok(None)
    }
    fn index_c_original_is_shared(&mut self, original: &Value) -> Result<bool, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        original.check_native_header()?;
        Ok(original.native_object_is_shared())
    }
    fn index_c_duplicate_original(&mut self, original: &Value) -> Result<Value, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let protocol = numeric
            .dialect()
            .native_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C duplicate issuer",
            ))?;
        original.duplicate_native_object_checked(
            protocol,
            &mut || numeric.current_for_value(original),
            &mut |value| numeric.string(value, protocol),
            &mut |error: &CmdError| numeric.retain_failure(error),
        )
    }
    fn index_c_binary_result(&mut self, bytes: Rc<[u8]>) -> Result<Value, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        Value::from_native_byte_array(bytes, self.actual_native_invocation_dialect())
            .map_err(Into::into)
    }
    fn index_c_binary_splice(&mut self, original: &Value, bytes: Rc<[u8]>) -> Result<(), CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let protocol = numeric
            .dialect()
            .native_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C binary replacement splice",
            ))?;
        original.native_append_binary_checked(protocol, bytes, &mut || {
            numeric.current_for_value(original)
        })
    }
    fn index_c_append_object(&mut self, result: &Value, original: &Value) -> Result<(), CmdError> {
        super::native_indexed_append::append_object(self, result, original)
    }
    fn index_c_append_unicode(&mut self, result: &Value, units: &[u32]) -> Result<(), CmdError> {
        super::native_indexed_append::append_unicode(self, result, units)
    }
    fn index_character_count(&mut self, original: &Value) -> Result<usize, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let (protocol, representation) =
            self.character_storage()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original Index character String producer",
                ))?;
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        original.native_character_count_checked(
            protocol,
            representation,
            &mut || numeric.current_for_value(original),
            &mut || numeric.string(original, protocol),
        )
    }
    fn index_list_elements(&mut self, original: &Value) -> Result<Vec<Value>, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        operation.check(self)?;
        original.check_native_header()?;
        let purpose =
            self.object_materialization()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original Index container List issuer",
                ))?;
        if purpose.protocol().is_jim084() {
            let context = self.native_jim_object_context();
            operation.check(self)?;
            let context = context?;
            let bound = original.bind_native_jim_context(&context);
            operation.check(self)?;
            original.check_native_header()?;
            bound?;
        }
        let numeric = OriginalNumericOps::in_original_scope(self, &operation)?;
        let members = original.native_object_list_elements_with_strings(
            purpose.protocol(),
            &mut || numeric.current_for_value(original),
            &mut |value| numeric.string(value, purpose.protocol()),
        )?;
        numeric.current_for_value(original)?;
        Ok(members
            .iter()
            .map(|member| member.native_lifetime_lease().into_value())
            .collect())
    }

    fn index_list_length(&mut self, value: &Value) -> Result<usize, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        list_length_using(
            self,
            value,
            &mut |interpreter, original| {
                OriginalNumericOps::in_original_scope(interpreter, &operation)?
                    .current_for_value(original)
            },
            NativeIndexOps::index_list_elements,
        )
    }
    fn index_list_member(
        &mut self,
        value: &Value,
        index: usize,
    ) -> Result<Option<tcl_cmd_core::index::IndexResult<Value>>, CmdError> {
        self.index_list_elements(value).map(|members| {
            members
                .into_iter()
                .nth(index)
                .map(tcl_cmd_core::index::IndexResult::Borrowed)
        })
    }
    fn original_jim_index_path(
        &mut self,
        original: &Value,
    ) -> Result<Option<Vec<Value>>, CmdError> {
        if self.actual_native_string_protocol() != Some(NativeStringProtocol::Jim084) {
            return Err(
                ValueError::CommandProtocolUnavailable("original Jim Index path issuer").into(),
            );
        }
        self.index_list_elements(original).map(Some)
    }
    fn original_jim_index(&mut self, original: &Value) -> Result<Option<i32>, CmdError> {
        native_jim_index::original_index(self, original).map(Some)
    }
    fn index_operand_bytes(&mut self, original: &Value) -> Result<Rc<[u8]>, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let purpose =
            self.object_materialization()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original Index String producer",
                ))?;
        OriginalNumericOps::in_original_scope(self, &operation)?
            .string(original, purpose.protocol())
    }
    fn textual_jim_index(&mut self, source: &[u8]) -> Result<Option<i32>, CmdError> {
        let original = Value::new_native_string_bytes(source);
        native_jim_index::original_index(self, &original).map(Some)
    }
}
impl NativeJimIndexObjects for Vm {
    type Scope = VmJimIndexScope;
    fn jim_index_scope(&mut self, original: &Value) -> Result<Self::Scope, CmdError> {
        let operation = NativeOperationScope::enter(self)?;
        let ops = OriginalNumericOps::in_original_scope(self, &operation)?;
        ops.current_for_value(original)?;
        if ops.dialect().native_string_protocol() != Some(NativeStringProtocol::Jim084) {
            return Err(ValueError::CommandProtocolUnavailable("original Jim Index issuer").into());
        }
        Ok(VmJimIndexScope {
            operation,
            header: original.native_lifetime_lease(),
        })
    }
    fn jim_index_check(&mut self, scope: &Self::Scope, original: &Value) -> Result<(), CmdError> {
        OriginalNumericOps::in_original_scope(self, &scope.operation)?
            .current_for_value(original)?;
        if scope.header.value().native_object_identity() != original.native_object_identity() {
            let refusal = tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(
                tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                    "original Index header does not match captured argv",
                ),
            );
            let first = self.retain_native_execution_refusal(refusal);
            return Err(CmdError::from_execution_refusal(first));
        }
        Ok(())
    }
    fn jim_index_integer(&mut self, original: &Value) -> Result<Option<i64>, CmdError> {
        original.native_integer_primary().map_err(Into::into)
    }
    fn jim_index_cached(&mut self, original: &Value) -> Result<Option<i32>, CmdError> {
        original.native_jim_index().map_err(Into::into)
    }
    fn jim_index_string(
        &mut self,
        scope: &Self::Scope,
        original: &Value,
    ) -> Result<Rc<[u8]>, CmdError> {
        self.jim_index_check(scope, original)?;
        OriginalNumericOps::in_original_scope(self, &scope.operation)?
            .string(original, NativeStringProtocol::Jim084)
    }
    fn jim_index_expression(
        &mut self,
        scope: &Self::Scope,
        original: &Value,
        input: JimIndexExpression<'_>,
    ) -> Result<i64, CmdError> {
        self.jim_index_check(scope, original)?;
        let expression = match input {
            // The +1 is the reached SetIndexFromAny expression owner, not an
            // admission/lifetime lease around getters or old-primary cleanup.
            JimIndexExpression::Original => original.clone(),
            JimIndexExpression::EndSuffix(source) => Value::new_native_string_bytes(source),
        };
        self.jim_index_check(scope, original)?;
        let reached = self.native_jim_wide_expression(&expression);
        self.jim_index_check(scope, original)?;
        drop(expression);
        self.jim_index_check(scope, original)?;
        reached
    }
    fn jim_index_install(
        &mut self,
        scope: &Self::Scope,
        original: &Value,
        index: JimIndex,
    ) -> Result<(), CmdError> {
        let ops = OriginalNumericOps::in_original_scope(self, &scope.operation)?;
        original.install_native_jim_index_checked(index, &mut || ops.current_for_value(original))
    }
}

// One selected original length policy; only the reached conversion door varies
// between a neutral ValueOps utility and the checked physical Index operation.
pub(super) fn list_length_using<E: From<ValueError>>(
    interpreter: &mut Vm,
    value: &Value,
    current: &mut impl FnMut(&mut Vm, &Value) -> Result<(), E>,
    convert: impl FnOnce(&mut Vm, &Value) -> Result<Vec<Value>, E>,
) -> Result<usize, E> {
    current(interpreter, value)?;
    let reached = (|interpreter: &mut Vm| -> Result<usize, E> {
        use tcl_native_model::native_stock_list::NativeObjectLengthAction;
        let purpose = interpreter
            .object_materialization()
            .ok_or(ValueError::CommandProtocolUnavailable("object list length"))?;
        value.check_native_header()?;
        let protocol = purpose.length_protocol();
        let class = value.stock_list_input_class();
        let canonical_empty = match value.resident_string_storage_identity() {
            Some(tcl_syntax::native_string::NativeStringStorageIdentity::CanonicalEmpty) => true,
            Some(tcl_syntax::native_string::NativeStringStorageIdentity::Unknown)
                if value
                    .resident_string_bytes()
                    .is_some_and(|bytes| bytes.is_empty()) =>
            {
                if protocol.action(class, true) != protocol.action(class, false) {
                    return Err(ValueError::CommandProtocolUnavailable(
                        "object list length storage identity",
                    )
                    .into());
                }
                false
            }
            _ => false,
        };
        match protocol.action(class, canonical_empty).ok_or(
            ValueError::CommandProtocolUnavailable("object list length storage"),
        )? {
            NativeObjectLengthAction::CachedList => value
                .native_list_backing_in(purpose.protocol())?
                .map(|backing| backing.len())
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "object list length storage",
                ))
                .map_err(Into::into),
            NativeObjectLengthAction::Constant(length) => Ok(length),
            NativeObjectLengthAction::ConvertToList => {
                convert(interpreter, value).map(|elements| elements.len())
            }
        }
    })(interpreter);
    current(interpreter, value)?;
    reached
}
