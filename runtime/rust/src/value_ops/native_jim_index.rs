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

//! Actual Jim Index conversion on Runtime's original physical headers.
use crate::{
    interp::{native_arguments::OriginalArguments, Interp},
    obj::{self, TclObj, TclObjType},
};
use std::rc::Rc;
use tcl_cmd_core::{
    index::NativeIndexOps,
    native_jim_index::{self, NativeJimIndexObjects},
    CmdError,
};
use tcl_syntax::{
    native_jim_index::{JimIndex, JimIndexExpression},
    native_string::NativeStringProtocol,
    value::ValueError,
};

/// Allocation-only selected key transport; its constructor role is explicit.
#[derive(Clone)]
pub struct RuntimeIndexKey {
    pointer: *mut TclObj,
    state: Rc<RuntimeIndexKeyState>,
}
struct RuntimeIndexKeyState {
    _header: obj::NativeObjectLifetime,
    created: std::cell::Cell<bool>,
    result: std::cell::RefCell<Option<obj::Owned>>,
}
impl Drop for RuntimeIndexKeyState {
    fn drop(&mut self) {
        if self.created.get() {
            // Selected fresh-zero key cleanup follows the actual C Bounce door.
            // A separately published reference remains an independent owner.
            if obj::allocation_is_live(self._header.as_ptr()) {
                crate::interp::drop_fresh(self._header.as_ptr());
            }
        }
    }
}
impl RuntimeIndexKey {
    fn held(value: obj::Owned) -> Self {
        let key = Self::borrowed(value.as_ptr());
        *key.state.result.borrow_mut() = Some(value);
        key
    }
    fn borrowed(pointer: *mut TclObj) -> Self {
        Self {
            pointer,
            state: Rc::new(RuntimeIndexKeyState {
                _header: obj::NativeObjectLifetime::retain(pointer),
                created: std::cell::Cell::new(false),
                result: std::cell::RefCell::new(None),
            }),
        }
    }
}

/// Allocation-only argv retention and original operation currency.
pub struct RuntimeJimIndexScope(OriginalArguments);
/// Currency-only complete indexed command entry; no operand getter authority.
pub struct RuntimeIndexOperation(
    OriginalArguments,
    Option<crate::interp::OriginalSourceConstruction>,
);
impl RuntimeIndexOperation {
    pub(crate) fn original_currency(
        &self,
    ) -> &crate::interp::native_operation_currency::NativeOperationCurrency {
        self.0.currency()
    }
}
impl NativeIndexOps for Interp {
    type IndexOperation = RuntimeIndexOperation;
    type IndexBinaryReceipt = Option<obj::NativePrimaryReceipt>;
    type IndexKeyOwner = RuntimeIndexKey;
    fn index_borrowed_key(&mut self, original: &*mut TclObj) -> Result<RuntimeIndexKey, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        Ok(RuntimeIndexKey::borrowed(*original))
    }
    fn index_created_key(&mut self, created: *mut TclObj) -> Result<RuntimeIndexKey, CmdError> {
        // This exact constructor has reached; its cleanup role is retained even
        // if a subsequent original-operation check refuses.
        let key = RuntimeIndexKey::borrowed(created);
        key.state.created.set(true);
        Ok(key)
    }
    fn index_key_value(owner: &RuntimeIndexKey) -> &*mut TclObj {
        &owner.pointer
    }
    fn index_key_argument(&mut self, owner: &RuntimeIndexKey) -> Result<*mut TclObj, CmdError> {
        let arguments = OriginalArguments::enter(self, &[owner.pointer])?;
        arguments.check_original_for(self, 0, owner.pointer)?;
        Ok(owner.pointer)
    }
    fn index_key_result(
        &mut self,
        owner: &RuntimeIndexKey,
        created: bool,
        _ancestor: bool,
    ) -> Result<tcl_cmd_core::index::IndexResult<*mut TclObj>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[owner.pointer])?;
        arguments.check_original_for(self, 0, owner.pointer)?;
        if created {
            owner.state.created.set(false);
        }
        Ok(if created {
            tcl_cmd_core::index::IndexResult::Created(owner.pointer)
        } else {
            tcl_cmd_core::index::IndexResult::Borrowed(owner.pointer)
        })
    }
    fn index_hold_key_result(
        &mut self,
        owner: &RuntimeIndexKey,
    ) -> Result<RuntimeIndexKey, CmdError> {
        let arguments = OriginalArguments::enter(self, &[owner.pointer])?;
        arguments.check_original_for(self, 0, owner.pointer)?;
        let held = RuntimeIndexKey::borrowed(owner.pointer);
        *held.state.result.borrow_mut() = Some(obj::Owned::retain(owner.pointer));
        Ok(held)
    }
    fn index_finish_held_key_result(
        &mut self,
        held: RuntimeIndexKey,
    ) -> Result<tcl_cmd_core::index::IndexResult<*mut TclObj>, CmdError> {
        // Currency is checked by the outer result owner after mandatory cleanup.
        // Transfer only this exact genuine child hold; no zero-header resurrection.
        let actual = held
            .state
            .result
            .borrow_mut()
            .take()
            .expect("selected child result hold");
        Ok(tcl_cmd_core::index::IndexResult::Detached(
            actual.into_native_unowned(),
        ))
    }

    fn enter_index_operation(&mut self) -> Result<Self::IndexOperation, CmdError> {
        let original = OriginalArguments::enter(self, &[])?;
        let source = self.original_source_construction()?;
        Ok(RuntimeIndexOperation(original, source))
    }
    fn check_index_operation(&mut self, original: &Self::IndexOperation) -> Result<(), CmdError> {
        original.0.check_for(self)?;
        if let Some(source) = &original.1 {
            source.check(self)?;
        }
        Ok(())
    }
    fn completed_jim_string_range(
        &mut self,
        original: &Self::IndexOperation,
        construction: &tcl_cmd_core::string::NativeJimStringRangeConstruction<'_, *mut TclObj>,
    ) -> Result<(), CmdError> {
        self.check_index_operation(original)?;
        self.record_original_namespace_info_range(original.1.as_ref(), construction)?;
        self.check_index_operation(original)
    }
    fn index_integer_result(
        &mut self,
        original: &Self::IndexOperation,
        integer: i64,
    ) -> Result<*mut TclObj, CmdError> {
        original.0.check_for(self)?;
        if self.index_c_version() != Some(tcl_dialect::TclVersion::V8_4) {
            return Ok(tcl_syntax::value::ValueOps::new_int(self, integer));
        }
        i32::try_from(integer).map_err(|_| {
            ValueError::CommandProtocolUnavailable("original C84 Index Int result width")
        })?;
        let cache = tcl_syntax::scalar_getter::NativeScalarCache::Tcl84Long(integer);
        let issuer = self.native_scalar_object_issuer_for_original(&original.0)?;
        let protocol = self
            .native_invocation_dialect()
            .native_scalar_getter_protocol()
            .ok_or(ValueError::ScalarNumericInputUnavailable)?;
        issuer.validate_cache(&cache, protocol)?;
        original.0.check_for(self)?;
        let created = obj::Owned::fresh(obj::new_obj());
        let reached = (|| -> Result<(), CmdError> {
            obj::bind_scalar_object_context(created.as_ptr(), issuer)?;
            obj::adopt_native_scalar_cache(created.as_ptr(), cache, protocol)?;
            obj::invalidate_string(created.as_ptr());
            original.0.check_for(self)
        })();
        if let Err(first) = reached {
            self.retain_index_failure(&first);
            drop(created);
            let _ = original.0.check_for(self);
            return Err(first);
        }
        Ok(created.into_native_unowned())
    }

    fn retain_index_failure(&mut self, error: &CmdError) {
        if let Some(first) = error.native_execution_refusal() {
            self.refuse_native_execution(first.clone());
        }
    }
    fn discard_owned_index_result(&mut self, created: *mut TclObj) {
        // The shared worker supplies an actual constructor/returned transport,
        // never its Borrowed input role. Genuine Bounce preserves an independent
        // reference published by a reached callback or an original List owner.
        if obj::allocation_is_live(created) {
            crate::interp::drop_fresh(created);
        }
    }

    fn original_c_list_index(
        &mut self,
        list: &*mut TclObj,
        indices: &[*mut TclObj],
        path: bool,
    ) -> Result<Option<tcl_cmd_core::index::IndexResult<*mut TclObj>>, CmdError> {
        if self.index_c_version().is_none() {
            return Ok(None);
        }
        self.original_list_index(*list, indices, path).map(|owner| {
            Some(tcl_cmd_core::index::IndexResult::ReturnedOwnedTransport(
                owner.into_native_unowned(),
            ))
        })
    }
    fn original_c_list_range(
        &mut self,
        list: &*mut TclObj,
        first: &*mut TclObj,
        last: &*mut TclObj,
    ) -> Result<Option<tcl_cmd_core::index::IndexResult<*mut TclObj>>, CmdError> {
        if self.index_c_version().is_none() {
            return Ok(None);
        }
        self.original_list_range(*list, *first, *last).map(|owner| {
            Some(tcl_cmd_core::index::IndexResult::ReturnedOwnedTransport(
                owner.into_native_unowned(),
            ))
        })
    }
    fn index_c_version(&self) -> Option<tcl_dialect::TclVersion> {
        self.invocation_string_protocol()
            .and_then(|protocol| protocol.tcl_version())
    }
    fn original_c_option_path(
        &mut self,
        original: &*mut TclObj,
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
        original: &*mut TclObj,
        command: tcl_cmd_core::native_option_index::OptionCommand,
    ) -> Result<Option<i64>, CmdError> {
        use tcl_native_model::native_numeric_error::NativeNumericCommandPurpose as Purpose;
        use tcl_syntax::scalar_getter::NativeScalarGetterValue;
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        let dialect = self.native_invocation_dialect();
        let purpose = match command {
            tcl_cmd_core::native_option_index::OptionCommand::Search => Purpose::ListSearchStride,
            tcl_cmd_core::native_option_index::OptionCommand::Sort => Purpose::ListSortStride,
        };
        let selected = dialect.native_numeric_command_protocol(purpose).ok_or(
            ValueError::CommandProtocolUnavailable("original list stride purpose"),
        )?;
        dialect
            .native_string_protocol()
            .ok_or(ValueError::ScalarNumericInputUnavailable)?;
        let reached = {
            let host = self.host();
            crate::typed_value::native_scalar_getter_with_environment_and_currency(
                *original,
                dialect,
                selected.getter_kind(),
                host.numeric_environment(),
                Some(arguments.currency()),
            )
        };
        // Check the captured original full cause before classifying ValueError.
        arguments.check_original_for(self, 0, *original)?;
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
    }
    fn original_list_number(
        &mut self,
        original: &*mut TclObj,
        command: tcl_cmd_core::native_option_index::OptionCommand,
        kind: tcl_cmd_core::index::ListNumericKind,
    ) -> Result<Option<tcl_cmd_core::index::ListNumber>, CmdError> {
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
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        let dialect = self.native_invocation_dialect();
        let selected = dialect.native_numeric_command_protocol(purpose).ok_or(
            ValueError::CommandProtocolUnavailable("original numeric list command purpose"),
        )?;
        dialect
            .native_string_protocol()
            .ok_or(ValueError::ScalarNumericInputUnavailable)?;
        let reached = {
            let host = self.host();
            crate::typed_value::native_scalar_getter_with_environment_and_currency(
                *original,
                dialect,
                selected.getter_kind(),
                host.numeric_environment(),
                Some(arguments.currency()),
            )
        };
        // Full saved cause wins before projecting the scalar worker's legacy ValueError.
        arguments.check_original_for(self, 0, *original)?;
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
    }
    fn index_c84_sort_member_hold(
        &mut self,
        original: &*mut TclObj,
    ) -> Result<RuntimeIndexKey, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        if self.index_c_version() != Some(tcl_dialect::TclVersion::V8_4) {
            return Err(
                ValueError::CommandProtocolUnavailable("original C84 sort member role").into(),
            );
        }
        let held = RuntimeIndexKey::borrowed(*original);
        *held.state.result.borrow_mut() = Some(obj::Owned::retain(*original));
        Ok(held)
    }
    fn index_sort_copy(&mut self, original: &*mut TclObj) -> Result<RuntimeIndexKey, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let protocol = self
            .invocation_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original sort List copy issuer",
            ))?;
        crate::list::native_list_copy_using(
            *original,
            protocol,
            &|| arguments.check_original_for(self, 0, *original),
            &|error| arguments.retain_refusal(error.into()),
        )
        .map(RuntimeIndexKey::held)
    }
    fn index_sort_duplicate(
        &mut self,
        original: &*mut TclObj,
        only_shared: bool,
    ) -> Result<RuntimeIndexKey, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        if only_shared && !obj::is_shared(*original) {
            return Ok(RuntimeIndexKey::borrowed(*original));
        }
        let copied = obj::duplicate_with_stage_check::<CmdError>(
            *original,
            &mut || arguments.check_original_for(self, 0, *original),
            &mut |error| {
                arguments.retain_refusal(error.clone());
            },
        )?;
        if self.index_jim_sort_selected() {
            // Jim_DuplicateObj is fresh-zero; Eval/result takes its own hold.
            self.index_created_key(copied)
        } else {
            Ok(RuntimeIndexKey::held(obj::Owned::fresh(copied)))
        }
    }
    fn index_sort_list(
        &mut self,
        members: Vec<*mut TclObj>,
        held: bool,
    ) -> Result<RuntimeIndexKey, CmdError> {
        let arguments = OriginalArguments::enter(self, &members)?;
        arguments.check_for(self)?;
        let protocol =
            self.invocation_string_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original sort List issuer",
                ))?;
        let list = crate::list::new_list_obj_native(&members, protocol);
        // Jim's lsort -stride groups are interpreter-created Lists.
        if protocol.is_jim084() {
            let context = self.native_jim_object_context();
            let bound =
                context.and_then(|context| crate::native_source::bind_context(list, &context));
            if let Err(error) = bound {
                crate::interp::drop_fresh(list);
                return Err(error.into());
            }
        }
        if held {
            Ok(RuntimeIndexKey::held(obj::Owned::fresh(list)))
        } else {
            self.index_created_key(list)
        }
    }
    fn index_sort_append(
        &mut self,
        list: &RuntimeIndexKey,
        members: &[*mut TclObj],
    ) -> Result<(), CmdError> {
        let arguments = OriginalArguments::enter(self, &[list.pointer])?;
        let protocol =
            self.invocation_string_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original sort List append issuer",
                ))?;
        crate::list::append_prepared_native_elements_using(
            list.pointer,
            members,
            protocol,
            &|| arguments.check_original_for(self, 0, list.pointer),
            &|error| arguments.retain_refusal(error.into()),
        )
    }
    fn index_sort_replace(
        &mut self,
        list: &RuntimeIndexKey,
        first: usize,
        delete: usize,
        members: &[*mut TclObj],
    ) -> Result<(), CmdError> {
        let arguments = OriginalArguments::enter(self, &[list.pointer])?;
        let protocol =
            self.invocation_string_protocol()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original sort List replacement issuer",
                ))?;
        crate::list::replace_prepared_native_range_using(
            list.pointer,
            first,
            delete,
            members,
            protocol,
            &|| arguments.check_original_for(self, 0, list.pointer),
            &|error| arguments.retain_refusal(error.into()),
        )
    }
    fn index_jim_sort_selected(&self) -> bool {
        self.native_invocation_dialect()
            .native_scalar_getter_protocol()
            .is_some_and(|selected| selected.is_jim084())
    }
    fn index_native_sort<E>(
        &mut self,
        indices: &mut [usize],
        compare: &mut impl FnMut(&mut Self, usize, usize) -> Result<core::cmp::Ordering, E>,
    ) -> Result<(), tcl_cmd_core::index::NativeSortError<E>> {
        let host = self.host();
        let environment = host.native_list_sorting_environment().ok_or_else(|| {
            tcl_cmd_core::index::NativeSortError::Operation(CmdError::from(
                ValueError::CommandProtocolUnavailable("original local C list sorting capability"),
            ))
        })?;
        tcl_cmd_core::index::native_sort_with_host(self, environment, indices, compare)
    }
    fn original_c_index(
        &mut self,
        original: &*mut TclObj,
        length: usize,
    ) -> Result<Option<i64>, CmdError> {
        let end = i64::try_from(length)
            .map_err(|_| ValueError::CommandProtocolUnavailable("original C Index length width"))?
            - 1;
        tcl_cmd_core::native_list_index::original_index(self, original, end, true)
    }
    fn index_c_select_binary(
        &mut self,
        original: &*mut TclObj,
        version: tcl_dialect::TclVersion,
    ) -> Result<Option<(Option<obj::NativePrimaryReceipt>, Rc<[u8]>)>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        if self.index_c_version() != Some(version) {
            return Err(ValueError::CommandProtocolUnavailable(
                "original C binary selection release",
            )
            .into());
        }
        let snapshot = obj::native_object_snapshot(*original)?;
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
        if crate::bytearray::native_string_protocol(*original) != self.invocation_string_protocol()
        {
            return Err(ValueError::CommandProtocolUnavailable(
                "original C binary selection issuer",
            )
            .into());
        }
        Ok(Some((
            (version == tcl_dialect::TclVersion::V8_4)
                .then(|| obj::NativePrimaryReceipt::capture(*original))
                .transpose()?,
            bytes,
        )))
    }
    fn index_c_check_binary_storage(
        &mut self,
        original: &*mut TclObj,
        receipt: &Option<obj::NativePrimaryReceipt>,
    ) -> Result<(), CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        receipt
            .as_ref()
            .ok_or(ValueError::CommandProtocolUnavailable(
                "unselected C84 binary storage receipt",
            ))?
            .check(*original)
            .map_err(|error| arguments.retain_refusal(CmdError::from(error)))
    }
    fn index_c_binary_bytes(&mut self, original: &*mut TclObj) -> Result<Rc<[u8]>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let dialect = self.native_invocation_dialect();
        let recipe = dialect.byte_array_string_recipe(None).ok_or(
            ValueError::CommandProtocolUnavailable("original C binary getter issuer"),
        )?;
        let policy =
            dialect
                .binary_data_conversion()
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "original C binary getter conversion",
                ))?;
        crate::bytearray::native_binary_bytes_checked(
            *original,
            policy,
            recipe,
            &mut || arguments.check_original_for(self, 0, *original),
            &mut || arguments.bytes(0).map(|bytes| bytes.to_vec()),
        )
        .map(Rc::from)
    }
    fn index_c_string_storage(
        &mut self,
        original: &*mut TclObj,
    ) -> Result<tcl_cmd_core::string::NativeCStringStorage, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let protocol = self
            .invocation_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C String storage issuer",
            ))?;
        obj::native_c_string_storage_checked(
            *original,
            protocol,
            &mut || arguments.check_original_for(self, 0, *original),
            &mut || arguments.bytes(0),
        )
    }
    fn index_c_plain_char(
        &mut self,
    ) -> Result<tcl_syntax::native_tcl_utf::NativeCPlainChar, CmdError> {
        let arguments = OriginalArguments::enter(self, &[])?;
        arguments.check_for(self)?;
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
    ) -> Result<*mut TclObj, CmdError> {
        if count != bytes.len() {
            return Err(ValueError::CommandProtocolUnavailable(
                "original counted C String slice extent",
            )
            .into());
        }
        let arguments = OriginalArguments::enter(self, &[])?;
        let protocol = self
            .invocation_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original counted C String constructor",
            ))?;
        arguments.check_for(self)?;
        let created = obj::new_string_bytes(&bytes);
        let reached = obj::set_native_append_string_checked(
            created,
            protocol,
            Some((
                bytes,
                tcl_syntax::native_string::NativeStringStorageIdentity::Allocated,
            )),
            Some(count),
            None,
            &mut || {
                arguments.check_for(self)?;
                obj::check_native_liveness(created).map_err(CmdError::from)
            },
        );
        match reached {
            Ok(()) => Ok(created),
            Err(error) => {
                arguments.retain_refusal(error.clone());
                crate::interp::drop_fresh(created);
                Err(error)
            }
        }
    }
    fn index_c_unicode_units(&mut self, original: &*mut TclObj) -> Result<Rc<[u32]>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let protocol = self
            .invocation_string_protocol()
            .filter(|protocol| protocol.tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C Unicode issuer",
            ))?;
        obj::native_unicode_units_checked(
            *original,
            protocol,
            &mut || arguments.check_original_for(self, 0, *original),
            &mut || arguments.bytes(0),
        )
    }
    fn index_c_pure_binary(
        &mut self,
        original: &*mut TclObj,
    ) -> Result<Option<Rc<[u8]>>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        let snapshot = obj::native_object_snapshot(*original)?;
        if let tcl_syntax::native_object::NativeObjectCacheSnapshot::ByteArray {
            bytes,
            proper: true,
        } = snapshot.cache
        {
            if crate::bytearray::native_string_protocol(*original)
                != self.invocation_string_protocol()
            {
                return Err(ValueError::CommandProtocolUnavailable(
                    "original C binary backing issuer",
                )
                .into());
            }
            return Ok(Some(bytes));
        }
        Ok(None)
    }
    fn index_c_original_is_shared(&mut self, original: &*mut TclObj) -> Result<bool, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        arguments.check_original_for(self, 0, *original)?;
        // SAFETY: exact live original; allocation leases leave native count unchanged.
        Ok(unsafe { (**original).ref_count > 1 })
    }
    fn index_c_duplicate_original(
        &mut self,
        original: &*mut TclObj,
    ) -> Result<*mut TclObj, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        obj::duplicate_with_stage_check(
            *original,
            &mut || arguments.check_original_for(self, 0, *original),
            &mut |error| {
                arguments.retain_refusal(error.clone());
            },
        )
    }
    fn index_c_binary_result(&mut self, bytes: Rc<[u8]>) -> Result<*mut TclObj, CmdError> {
        let arguments = OriginalArguments::enter(self, &[])?;
        let recipe = self
            .native_invocation_dialect()
            .byte_array_string_recipe(None)
            .filter(|recipe| recipe.protocol().tcl_version().is_some())
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C binary replacement constructor",
            ))?;
        arguments.check_for(self)?;
        Ok(crate::bytearray::new_byte_array(&bytes, recipe))
    }
    fn index_c_binary_splice(
        &mut self,
        original: &*mut TclObj,
        bytes: Rc<[u8]>,
    ) -> Result<(), CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let recipe = self
            .native_invocation_dialect()
            .byte_array_string_recipe(None)
            .filter(|recipe| {
                Some(recipe.protocol()) == crate::bytearray::native_string_protocol(*original)
            })
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C binary replacement splice",
            ))?;
        crate::bytearray::set_native_append_bytes_checked(*original, &bytes, recipe, &mut || {
            arguments.check_original_for(self, 0, *original)
        })
    }
    fn index_c_append_object(
        &mut self,
        result: &*mut TclObj,
        original: &*mut TclObj,
    ) -> Result<(), CmdError> {
        super::native_indexed_append::append_object(self, *result, *original)
    }
    fn index_c_append_unicode(
        &mut self,
        result: &*mut TclObj,
        units: &[u32],
    ) -> Result<(), CmdError> {
        super::native_indexed_append::append_unicode(self, *result, units)
    }
    fn index_character_count(&mut self, original: &*mut TclObj) -> Result<usize, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let dialect = self.native_invocation_dialect();
        let provider = Some(
            tcl_native_model::native_string_materialization::LogicalStringProvider::Tcl84CoreSimulation,
        );
        let protocol = dialect
            .native_string_materialization(provider)
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original Index character String producer",
            ))?
            .protocol();
        let representation = dialect
            .string_length_representation_with_provider(provider)
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original Index character count representation",
            ))?;
        obj::native_character_count_checked(
            *original,
            protocol,
            representation,
            &mut || arguments.check_original_for(self, 0, *original),
            &mut || arguments.bytes(0),
        )
    }
    fn index_list_elements(
        &mut self,
        original: &*mut TclObj,
    ) -> Result<Vec<*mut TclObj>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*original])?;
        let protocol = self.native_invocation_dialect().native_string_materialization(
            Some(tcl_native_model::native_string_materialization::LogicalStringProvider::Tcl84CoreSimulation),
        ).ok_or(ValueError::CommandProtocolUnavailable("original Index container List issuer"))?.protocol();
        if protocol.is_jim084() {
            let context = self.native_jim_object_context();
            arguments.check_for(self)?;
            let context = context?;
            let bound = crate::native_source::bind_context(*original, &context);
            arguments.check_original_for(self, 0, *original)?;
            bound?;
        }
        crate::list::list_elements_native_using(
            *original,
            protocol,
            &|| arguments.check_original_for(self, 0, *original),
            &|error| arguments.retain_refusal(error.into()),
        )
    }

    fn index_list_length(&mut self, value: &*mut TclObj) -> Result<usize, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*value])?;
        list_length_using(
            self,
            value,
            &mut |actual, original| arguments.check_original_for(actual, 0, *original),
            |interpreter, original| interpreter.index_list_elements(original),
        )
    }
    fn index_list_member(
        &mut self,
        value: &*mut TclObj,
        index: usize,
    ) -> Result<Option<tcl_cmd_core::index::IndexResult<*mut TclObj>>, CmdError> {
        let arguments = OriginalArguments::enter(self, &[*value])?;
        let reached =
            if crate::native_arithseries::is_series(*value) {
                let protocol = self.invocation_string_protocol().ok_or(
                    ValueError::CommandProtocolUnavailable("abstract native Index"),
                )?;
                crate::native_arithseries::index_in(*value, index, protocol)
                    .map(|member| member.map(tcl_cmd_core::index::IndexResult::Created))
                    .map_err(Into::into)
            } else {
                self.index_list_elements(value).map(|members| {
                    members
                        .into_iter()
                        .nth(index)
                        .map(tcl_cmd_core::index::IndexResult::Borrowed)
                })
            };
        arguments.check_original_for(self, 0, *value)?;
        reached
    }
    fn original_jim_index_path(
        &mut self,
        original: &*mut TclObj,
    ) -> Result<Option<Vec<*mut TclObj>>, CmdError> {
        if self.invocation_string_protocol() != Some(NativeStringProtocol::Jim084) {
            return Err(
                ValueError::CommandProtocolUnavailable("original Jim Index path issuer").into(),
            );
        }
        self.index_list_elements(original).map(Some)
    }
    fn original_jim_index(&mut self, original: &*mut TclObj) -> Result<Option<i32>, CmdError> {
        native_jim_index::original_index(self, original).map(Some)
    }
    fn index_operand_bytes(&mut self, original: &*mut TclObj) -> Result<Rc<[u8]>, CmdError> {
        OriginalArguments::enter(self, &[*original])?.bytes(0)
    }
    fn textual_jim_index(&mut self, source: &[u8]) -> Result<Option<i32>, CmdError> {
        let original = obj::Owned::fresh(obj::new_string_bytes(source));
        native_jim_index::original_index(self, &original.as_ptr()).map(Some)
    }
}
impl NativeJimIndexObjects for Interp {
    type Scope = RuntimeJimIndexScope;
    fn jim_index_scope(&mut self, original: &*mut TclObj) -> Result<Self::Scope, CmdError> {
        let scope = OriginalArguments::enter(self, &[*original])?;
        if self.invocation_string_protocol() != Some(NativeStringProtocol::Jim084) {
            return Err(ValueError::CommandProtocolUnavailable("original Jim Index issuer").into());
        }
        Ok(RuntimeJimIndexScope(scope))
    }
    fn jim_index_check(
        &mut self,
        scope: &Self::Scope,
        original: &*mut TclObj,
    ) -> Result<(), CmdError> {
        scope.0.check_original_for(self, 0, *original)
    }
    fn jim_index_integer(&mut self, original: &*mut TclObj) -> Result<Option<i64>, CmdError> {
        obj::check_native_liveness(*original)?;
        Ok(
            core::ptr::eq(obj::obj_type_ptr(*original), &obj::TCL_INT_TYPE)
                .then(|| i64::from_ne_bytes(obj::internal_rep(*original).to_ne_bytes())),
        )
    }
    fn jim_index_cached(&mut self, original: &*mut TclObj) -> Result<Option<i32>, CmdError> {
        obj::check_native_liveness(*original)?;
        Ok(
            core::ptr::eq(obj::obj_type_ptr(*original), &JIM_INDEX_TYPE).then(|| {
                tcl_syntax::number::native_int32_low_bits(i64::from_ne_bytes(
                    obj::internal_rep(*original).to_ne_bytes(),
                ))
            }),
        )
    }
    fn jim_index_string(
        &mut self,
        scope: &Self::Scope,
        original: &*mut TclObj,
    ) -> Result<Rc<[u8]>, CmdError> {
        self.jim_index_check(scope, original)?;
        scope.0.bytes(0)
    }
    fn jim_index_expression(
        &mut self,
        scope: &Self::Scope,
        original: &*mut TclObj,
        input: JimIndexExpression<'_>,
    ) -> Result<i64, CmdError> {
        self.jim_index_check(scope, original)?;
        let expression = match input {
            // Genuine GetWideExpr temporary reference, after original String.
            JimIndexExpression::Original => obj::Owned::retain(*original),
            JimIndexExpression::EndSuffix(source) => {
                obj::Owned::fresh(obj::new_string_bytes(source))
            }
        };
        self.jim_index_check(scope, original)?;
        let reached = crate::builtins::native_jim_wide_expression(self, expression.as_ptr());
        self.jim_index_check(scope, original)?;
        drop(expression);
        self.jim_index_check(scope, original)?;
        reached
    }
    fn jim_index_install(
        &mut self,
        scope: &Self::Scope,
        original: &*mut TclObj,
        index: JimIndex,
    ) -> Result<(), CmdError> {
        self.jim_index_check(scope, original)?;
        obj::change_type_with_stage_check(
            *original,
            &JIM_INDEX_TYPE,
            u64::from(u32::from_ne_bytes(index.0.to_ne_bytes())),
            &mut || self.jim_index_check(scope, original),
        )?;
        self.jim_index_check(scope, original)
    }
}
extern "C" fn update_jim_index(original: *mut TclObj) {
    let index = JimIndex(tcl_syntax::number::native_int32_low_bits(
        i64::from_ne_bytes(obj::internal_rep(original).to_ne_bytes()),
    ));
    // SAFETY: exact live scalar descriptor owns no child or callback payload.
    unsafe {
        obj::set_string_rep(original, &index.string_bytes());
    }
}
static JIM_INDEX_TYPE: TclObjType = TclObjType {
    name: c"index".as_ptr(),
    free_int_rep_proc: None,
    dup_int_rep_proc: None,
    update_string_proc: Some(update_jim_index),
    set_from_any_proc: None,
};

// One selected original length policy; only the reached conversion door varies
// between a neutral ValueOps utility and the checked physical Index operation.
pub(crate) fn list_length_using<E: From<ValueError>>(
    interpreter: &mut Interp,
    value: &*mut TclObj,
    current: &mut impl FnMut(&mut Interp, &*mut TclObj) -> Result<(), E>,
    convert: impl FnOnce(&mut Interp, &*mut TclObj) -> Result<Vec<*mut TclObj>, E>,
) -> Result<usize, E> {
    current(interpreter, value)?;
    let reached = (|interpreter: &mut Interp| -> Result<usize, E> {
        obj::check_native_liveness(*value)?;
        if crate::native_arithseries::is_series(*value) {
            let protocol = interpreter.invocation_string_protocol().ok_or(
                ValueError::CommandProtocolUnavailable("abstract native Length"),
            )?;
            return crate::native_arithseries::length_in(*value, protocol)?
                .ok_or(ValueError::CommandProtocolUnavailable(
                    "abstract native Length",
                ))
                .map_err(Into::into);
        }
        use tcl_native_model::native_stock_list::{
            LogicalListLengthProvider, NativeObjectLengthAction,
        };
        let protocol = interpreter
            .native_invocation_dialect()
            .object_length_protocol(Some(LogicalListLengthProvider::Tcl84CoreSimulation))
            .ok_or(ValueError::CommandProtocolUnavailable("object list length"))?;
        let action = protocol
            .action(
                obj::stock_list_input_class(*value),
                obj::has_canonical_empty_string(*value),
            )
            .ok_or(ValueError::CommandProtocolUnavailable(
                "object list length storage",
            ))?;
        match action {
            NativeObjectLengthAction::CachedList => crate::list::cached_length(*value)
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

#[cfg(test)]
mod tests;

/// A string measured from C as this runtime holds it: 8.6 spells a surrogate
/// pair in six bytes, held here as the four of its character.
#[cfg(all(test, have_tommath))]
fn held_bytes(dialect: &str, measured: Vec<u8>) -> Vec<u8> {
    if dialect != "tcl8.6" || !measured.contains(&0xed) {
        return measured;
    }
    let utf = tcl_syntax::native_tcl_utf::NativeTclUtf::for_version(tcl_dialect::TclVersion::V8_6);
    utf.encode_string(&utf.decode_units(&measured)).unwrap()
}

#[cfg(all(test, have_tommath))]
mod replacement_native_rows629 {
    use super::*;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/native_original_string_replacement629/software_controls.rs"
    ));

    fn kind(value: *mut TclObj) -> String {
        let descriptor = obj::obj_type_ptr(value);
        if descriptor.is_null() {
            return "none".to_owned();
        }
        // SAFETY: selected live original/fresh result descriptor.
        unsafe {
            std::ffi::CStr::from_ptr((*descriptor).name)
                .to_str()
                .unwrap()
                .to_owned()
        }
    }

    #[test]
    fn original_replacement_matches_every_native_observed_projection() {
        // naming.string.original-counted-replacement-and-index-stages
        // docs/design/analysis/name-resolution-proofs/string-original-counted-replacement-and-index-stages.md
        // Direct software API controls compare retained public cache/alias/string
        // projections, not EvalObjv stack holds, guest-result publication, native
        // process counters, private C fields, callback chronology or teardown.
        // C84/85 signed-char observations apply to this actual local signed backend.
        assert_eq!(
            tcl_runtime_api::native_c_string_abi::supported_backend_plain_char(),
            tcl_syntax::native_tcl_utf::NativeCPlainChar::Signed
        );
        for row in ROWS {
            let mut interpreter = Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect(row.dialect),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            let inputs = row.input.map(unhex);
            let subject = obj::Owned::fresh(obj::new_string_bytes(&inputs[0]));
            let first =
                (!row.alias_first).then(|| obj::Owned::fresh(obj::new_string_bytes(&inputs[1])));
            let first_pointer = first.as_ref().map_or(subject.as_ptr(), obj::Owned::as_ptr);
            let last =
                (!row.alias_last).then(|| obj::Owned::fresh(obj::new_string_bytes(&inputs[2])));
            let last_pointer = last.as_ref().map_or(first_pointer, obj::Owned::as_ptr);
            let replacement = (!row.alias_replacement)
                .then(|| obj::Owned::fresh(obj::new_string_bytes(&inputs[3])));
            let replacement_pointer = replacement
                .as_ref()
                .map_or(subject.as_ptr(), obj::Owned::as_ptr);
            let args = [
                subject.as_ptr(),
                first_pointer,
                last_pointer,
                replacement_pointer,
            ];
            let reached = tcl_cmd_core::string::replace(
                &mut interpreter,
                &args[..if row.omit { 3 } else { 4 }],
                tcl_syntax::number::NumberSyntax::Tcl90,
            );
            let label = (row.dialect, row.case, row.stream_sha);
            for (argument, expected) in args.iter().zip(row.argument_types) {
                assert_eq!(kind(*argument), expected, "{label:?}");
            }
            match reached {
                Ok(result) => {
                    assert_eq!(row.code, 0, "{label:?}");
                    let result = obj::Owned::retain(result); // genuine returned-result reference
                    let snapshot = obj::native_object_snapshot(result.as_ptr()).unwrap();
                    assert_eq!(kind(result.as_ptr()), row.result_type, "{label:?}");
                    assert_eq!(snapshot.resident.is_some(), row.resident, "{label:?}");
                    assert_eq!(
                        result.as_ptr() == subject.as_ptr(),
                        row.alias_subject,
                        "{label:?}"
                    );
                    if let tcl_syntax::native_object::NativeObjectCacheSnapshot::JimString {
                        num_chars,
                    } = snapshot.cache
                    {
                        assert_eq!(num_chars, row.count, "{label:?}");
                    }
                    assert_eq!(
                        interpreter
                            .native_object_string_bytes(result.as_ptr())
                            .unwrap()
                            .as_ref(),
                        held_bytes(row.dialect, unhex(row.output)),
                        "{label:?}"
                    );
                }
                Err(error) => {
                    assert_eq!(row.code, 1, "{label:?}");
                    assert!(error.native_execution_refusal().is_none(), "{label:?}");
                    assert_eq!(error.message_bytes(), unhex(row.output), "{label:?}");
                    // CmdCore returns a Guest error object; it does not publish
                    // the original native interpreter's error-result header.
                }
            }
            assert_eq!(
                interpreter
                    .native_object_string_bytes(subject.as_ptr())
                    .unwrap()
                    .as_ref(),
                unhex(row.subject_output),
                "{label:?}"
            );
        }
    }
}

#[cfg(all(test, have_tommath))]
mod direct_binary_native_rows634a {
    use super::*;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/native_original_direct_binary_replacement634a/software_controls.rs"
    ));
    fn unhex(bytes: &str) -> Vec<u8> {
        bytes
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }
    #[test]
    fn original_direct_c9_binary_replacement_matches_deterministic_native_roles() {
        // naming.string.original-binary-replacement-direct-helper-sharing
        // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-direct-helper-sharing.md
        // Direct parsed-range API, exact input constructor/native references;
        // pre-result-getter public primaries/aliases and counted String bytes.
        // This test does not invoke EvalObjv, parse indices or model its argv holds.
        for row in DIRECT_ROWS {
            let mut interpreter = Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect(row.dialect),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            let dialect = interpreter.native_invocation_dialect();
            let recipe = dialect.byte_array_string_recipe(None).unwrap();
            let subject = obj::Owned::fresh(crate::bytearray::new_byte_array(
                &[0x41, 0, 0xff, 0x5a],
                recipe,
            ));
            let replacement =
                obj::Owned::fresh(crate::bytearray::new_byte_array(&[0x51, 0xfe], recipe));
            let extra = row.shared.then(|| obj::Owned::retain(subject.as_ptr()));
            if row.resident_subject {
                interpreter
                    .native_object_string_bytes(subject.as_ptr())
                    .unwrap();
            }
            if row.resident_replacement {
                interpreter
                    .native_object_string_bytes(replacement.as_ptr())
                    .unwrap();
            }
            assert_eq!(
                unsafe { (*subject.as_ptr()).ref_count },
                if row.shared { 2 } else { 1 }
            );
            let reached = tcl_cmd_core::string::replace_c_parsed_range(
                &mut interpreter,
                &subject.as_ptr(),
                row.first,
                row.count,
                (!row.omit).then_some(&replacement.as_ptr()),
                row.in_place,
            );
            let label = (row.dialect, row.case, row.stream_sha);
            match row.output {
                Some(output) => {
                    let result = reached.unwrap();
                    assert_eq!(result == subject.as_ptr(), row.alias_subject, "{label:?}");
                    assert_eq!(
                        result == replacement.as_ptr(),
                        row.alias_replacement,
                        "{label:?}"
                    );
                    let snapshot = obj::native_object_snapshot(result).unwrap();
                    assert!(
                        matches!(
                            snapshot.cache,
                            tcl_syntax::native_object::NativeObjectCacheSnapshot::ByteArray {
                                proper: true,
                                ..
                            }
                        ),
                        "{label:?}"
                    );
                    assert!(snapshot.resident.is_none(), "{label:?}");
                    let result = obj::Owned::retain(result); // actual returned-result reference
                    assert_eq!(
                        interpreter
                            .native_object_string_bytes(result.as_ptr())
                            .unwrap()
                            .as_ref(),
                        unhex(output),
                        "{label:?}"
                    );
                }
                None => {
                    // The reached native branch has an unspecified initial prefix.
                    // Assert refusal of that missing producer, never its observed bytes.
                    let failure = reached.unwrap_err();
                    assert!(matches!(failure.native_execution_refusal(), Some(tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable("uninitialised original C binary replacement constructor")))), "{label:?}");
                }
            }
            assert_eq!(
                interpreter
                    .native_object_string_bytes(subject.as_ptr())
                    .unwrap()
                    .as_ref(),
                unhex(row.subject_output),
                "{label:?}"
            );
            drop(extra);
        }
    }
}

#[cfg(all(test, have_tommath))]
mod index_key_ownership_controls {
    use super::*;
    fn actual() -> Interp {
        Interp::with_native_core(
            crate::interp::default_host(),
            crate::environment::profile_for_dialect("tcl9.0"),
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .unwrap()
    }
    fn series() -> obj::Owned {
        let plan = tcl_cmd_core::lseq::decode(&[b"5"])
            .unwrap_or_else(|_| panic!("valid five-element original series fixture"));
        let value = tcl_cmd_core::lseq::prepare_series(&plan).unwrap().unwrap();
        obj::Owned::fresh(
            crate::native_arithseries::new_series(
                value,
                NativeStringProtocol::C(tcl_dialect::TclVersion::V9_0),
            )
            .unwrap(),
        )
    }
    #[test]
    fn abstract_index_key_clones_keep_fresh_zero_role_without_native_references_or_element_cache() {
        // naming.list.arithseries-original-multiple-index-conversion
        // docs/design/analysis/name-resolution-proofs/list-arithseries-original-multiple-index-conversion.md
        // Genuine Runtime abstract Index constructor and allocation guard API.
        // Guard/refcount/cache cleanup predicates are software controls, not new
        // native callback/refcount observations from the counted command proof.
        let mut interpreter = actual();
        let original = series();
        let key =
            tcl_cmd_core::index::drill(&mut interpreter, &original.as_ptr(), &[b"2".to_vec()])
                .unwrap();
        let pointer = *tcl_cmd_core::index::key_value::<Interp>(&key);
        let lifetime = obj::NativeObjectLifetime::retain(pointer);
        assert_eq!(unsafe { (*pointer).ref_count }, 0);
        assert!(!crate::native_arithseries::has_element_cache(
            original.as_ptr()
        ));
        assert_eq!(
            crate::native_arithseries::native_header_count(original.as_ptr()),
            1
        );
        let clone = key.clone();
        assert_eq!(unsafe { (*pointer).ref_count }, 0);
        drop(key);
        assert!(obj::allocation_is_live(pointer));
        drop(clone);
        assert!(!obj::allocation_is_live(pointer));
        drop(lifetime);
    }
    #[test]
    fn nested_selected_member_has_actual_hold_before_created_parent_cleanup_and_detached_result() {
        // naming.list.arithseries-original-multiple-index-conversion
        // docs/design/analysis/name-resolution-proofs/list-arithseries-original-multiple-index-conversion.md
        // Shared key-result API preserves child lifetime across actual created
        // parent retirement; this is an independent software ownership control.
        let mut interpreter = actual();
        let original = series();
        let key = tcl_cmd_core::index::drill(
            &mut interpreter,
            &original.as_ptr(),
            &[b"2".to_vec(), b"0".to_vec()],
        )
        .unwrap();
        let child = *tcl_cmd_core::index::key_value::<Interp>(&key);
        let lifetime = obj::NativeObjectLifetime::retain(child);
        assert_eq!(unsafe { (*child).ref_count }, 1); // created List parent owns member
        let result = tcl_cmd_core::index::key_result(&mut interpreter, key).unwrap();
        let tcl_cmd_core::index::IndexResult::Detached(result) = result else {
            panic!("actual selected child transport")
        };
        assert_eq!(result, child);
        assert_eq!(unsafe { (*child).ref_count }, 0);
        assert!(obj::allocation_is_live(child));
        assert_eq!(obj::bytes_of(child), b"2");
        interpreter.discard_owned_index_result(result);
        assert!(!obj::allocation_is_live(child));
        drop(lifetime);
        assert!(!crate::native_arithseries::has_element_cache(
            original.as_ptr()
        ));
    }
}

#[cfg(all(test, have_tommath))]
mod indexed_binary_native_projections633 {
    use super::*;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/native_original_binary_replacement633/software_controls.rs"
    ));
    fn unhex(bytes: &str) -> Vec<u8> {
        bytes
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }
    #[test]
    fn original_indexed_binary_inputs_match_supported_native_public_projections() {
        // naming.string.original-binary-replacement-sharing-and-result-roles
        // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-sharing-and-result-roles.md
        // Every native633 input controls supported cache/type/String geometry.
        // This direct API supplies its own explicit caller references. It does
        // not copy measured EvalObjv temporary holds, fresh aliases, reference
        // counts or subject bytes after an independently allowed in-place splice.
        // Direct helper sharing/result roles have separate634a controls.
        for row in INDEXED_BINARY_ROWS {
            let mut interpreter = Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect(row.dialect),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            let recipe = interpreter
                .native_invocation_dialect()
                .byte_array_string_recipe(None)
                .unwrap();
            let input = row.input.map(unhex);
            let subject = obj::Owned::fresh(if row.binary_subject {
                crate::bytearray::new_byte_array(&input[0], recipe)
            } else {
                obj::new_string_bytes(&input[0])
            });
            let first = obj::Owned::fresh(obj::new_string_bytes(&input[1]));
            let last = obj::Owned::fresh(obj::new_string_bytes(&input[2]));
            let replacement = obj::Owned::fresh(if row.binary_replacement {
                crate::bytearray::new_byte_array(&input[3], recipe)
            } else {
                obj::new_string_bytes(&input[3])
            });
            let extra = row.shared.then(|| obj::Owned::retain(subject.as_ptr()));
            if row.resident_subject {
                interpreter
                    .native_object_string_bytes(subject.as_ptr())
                    .unwrap();
            }
            if row.resident_replacement {
                interpreter
                    .native_object_string_bytes(replacement.as_ptr())
                    .unwrap();
            }
            let args = [
                subject.as_ptr(),
                first.as_ptr(),
                last.as_ptr(),
                replacement.as_ptr(),
            ];
            let reached = tcl_cmd_core::string::replace(
                &mut interpreter,
                &args[..if row.omit { 3 } else { 4 }],
                tcl_syntax::number::NumberSyntax::Tcl90,
            );
            let label = (row.dialect, row.case, row.stream_sha);
            for (argument, expected) in args.iter().zip(row.argument_types) {
                let descriptor = obj::obj_type_ptr(*argument);
                let actual = if descriptor.is_null() {
                    "none"
                } else {
                    unsafe { std::ffi::CStr::from_ptr((*descriptor).name) }
                        .to_str()
                        .unwrap()
                };
                assert_eq!(actual, expected, "{label:?}");
            }
            match row.output {
                Some(output) => {
                    let result = reached.unwrap();
                    let descriptor = obj::obj_type_ptr(result);
                    let kind = if descriptor.is_null() { "none" } else { unsafe { std::ffi::CStr::from_ptr((*descriptor).name) }.to_str().unwrap() };
                    assert_eq!(kind, row.result_type, "{label:?}");
                    assert_eq!(obj::native_object_snapshot(result).unwrap().resident.is_some(), row.resident, "{label:?}");
                    let result = obj::Owned::retain(result);
                    assert_eq!(interpreter.native_object_string_bytes(result.as_ptr()).unwrap().as_ref(), unhex(output), "{label:?}");
                }
                None => assert!(matches!(reached.unwrap_err().native_execution_refusal(), Some(tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable("uninitialised original C binary replacement constructor")))), "{label:?}"),
            }
            drop(extra);
        }
    }
}

#[cfg(all(test, have_tommath))]
mod parsed_empty_duplicate_control {
    use super::*;
    #[test]
    fn omitted_zero_count_without_in_place_uses_original_duplicate_constructor() {
        // naming.string.original-binary-replacement-direct-helper-sharing
        // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-direct-helper-sharing.md
        // The pinned helper source includes this early duplicate branch. This
        // direct software constructor control is not one of the16 native rows.
        let mut interpreter = Interp::with_native_core(
            crate::interp::default_host(),
            crate::environment::profile_for_dialect("tcl9.0"),
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .unwrap();
        let subject = obj::Owned::fresh(obj::new_string_bytes(b"a\0b"));
        let duplicate = tcl_cmd_core::string::replace_c_parsed_range(
            &mut interpreter,
            &subject.as_ptr(),
            1,
            0,
            None,
            false,
        )
        .unwrap();
        assert_ne!(duplicate, subject.as_ptr());
        assert_eq!(unsafe { (*duplicate).ref_count }, 0);
        let duplicate = obj::Owned::fresh(duplicate);
        assert_eq!(obj::bytes_of(duplicate.as_ptr()), b"a\0b");
        assert_eq!(unsafe { (*subject.as_ptr()).ref_count }, 1);
    }
}

#[cfg(all(test, have_tommath))]
mod original_index_range_native_rows635 {
    use super::*;
    include!("../../tests/data/native_original_index_range635/software_controls.rs");
    fn type_name(value: *mut TclObj) -> &'static str {
        let kind = obj::obj_type_ptr(value);
        if kind.is_null() {
            "none"
        } else {
            unsafe { std::ffi::CStr::from_ptr((*kind).name) }
                .to_str()
                .unwrap()
        }
    }
    #[test]
    fn original_index_and_range_project_exact_measured_public_predicates() {
        // naming.string.original-counted-index-range-storage-and-results
        // docs/design/analysis/name-resolution-proofs/string-original-counted-index-range-storage-and-results.md
        // Direct API provides its own original owners. We compare public type,
        // residency, deterministic byte and alias predicates, not EvalObjv
        // temporary refcounts or unobserved native private Unicode caches.
        assert_eq!(ROWS.len(), 116);
        for row in ROWS {
            let mut ops = Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect(row.dialect),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            let dialect = ops.native_invocation_dialect();
            let inputs = row.input.map(unhex);
            let subject = obj::Owned::fresh(match row.producer {
                0 => obj::new_string_bytes(&inputs[0]),
                1 => crate::bytearray::new_byte_array(
                    &inputs[0],
                    dialect.byte_array_string_recipe(None).unwrap(),
                ),
                2 => obj::new_native_unicode_obj(Rc::from([0x41, 0xd83d, 0xde00, 0x5a]), dialect)
                    .unwrap(),
                _ => unreachable!(),
            });
            let first =
                (!row.alias_first).then(|| obj::Owned::fresh(obj::new_string_bytes(&inputs[1])));
            let first = first.as_ref().unwrap_or(&subject);
            let last =
                (!row.alias_last).then(|| obj::Owned::fresh(obj::new_string_bytes(&inputs[2])));
            let last = last.as_ref().unwrap_or(first);
            let extra = row.shared.then(|| obj::Owned::retain(subject.as_ptr()));
            if row.materialise {
                ops.index_operand_bytes(&subject.as_ptr()).unwrap();
            }
            let args = [subject.as_ptr(), first.as_ptr(), last.as_ptr()];
            let reached = if row.range {
                tcl_cmd_core::string::range(
                    &mut ops,
                    &args[0],
                    &args[1],
                    &args[2],
                    tcl_syntax::number::NumberSyntax::Tcl90,
                )
            } else {
                tcl_cmd_core::string::index(
                    &mut ops,
                    &args[0],
                    &args[1],
                    tcl_syntax::number::NumberSyntax::Tcl90,
                )
            };
            let label = (row.dialect, row.case, row.stream_sha);
            for (argument, expected) in args.iter().zip(row.argument_types) {
                assert_eq!(type_name(*argument), expected, "{label:?}");
            }
            if row.code == 0 {
                let result = obj::Owned::fresh(reached.unwrap());
                assert_eq!(type_name(result.as_ptr()), row.result_type, "{label:?}");
                assert_eq!(
                    obj::has_string_rep(result.as_ptr()),
                    row.resident,
                    "{label:?}"
                );
                assert_eq!(
                    result.as_ptr() == subject.as_ptr(),
                    row.alias_subject,
                    "{label:?}"
                );
                assert_eq!(
                    ops.index_operand_bytes(&result.as_ptr()).unwrap().as_ref(),
                    held_bytes(row.dialect, unhex(row.output)),
                    "{label:?}"
                );
            } else {
                let error = reached.unwrap_err();
                assert!(error.native_execution_refusal().is_none(), "{label:?}");
                assert_eq!(error.message_bytes(), unhex(row.output), "{label:?}");
            }
            // Only a subject built from units is spelled here; text keeps its bytes.
            let subject_output = match row.producer {
                2 => held_bytes(row.dialect, unhex(row.subject_output)),
                _ => unhex(row.subject_output),
            };
            assert_eq!(
                ops.index_operand_bytes(&subject.as_ptr()).unwrap().as_ref(),
                subject_output,
                "{label:?}"
            );
            drop(extra);
        }
    }
}

#[cfg(test)]
mod original_c_string_stage_controls637;

#[cfg(test)]
#[path = "native_jim_index/c84_integer_result_tests.rs"]
mod c84_integer_result_tests;
