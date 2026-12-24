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

//! Increment's physical receiver survives callbacks without a borrowed guard.

use super::{Code, Interp};
use crate::{
    frame::VarError,
    obj::Owned,
    obj::{self, TclObj},
};
use tcl_native_model::native_rmw::{NativeRmwOperation, NativeRmwReadFailure, NativeRmwReadPolicy};

struct IncrementTarget<'a> {
    cached_sum: Option<(i64, i64)>,
    name: &'a [u8],
    root: &'a [u8],
    element: Option<&'a [u8]>,
    originals: Option<(Option<*mut TclObj>, Option<*mut TclObj>, bool)>,
    /// The array is a compiled local, which a failed lookup does not name in
    /// its `-errorcode`.
    slot: bool,
}

impl Interp {
    /// Execute the selected C read/modify/write protocol, or leave another
    /// native container protocol to its existing adapter.
    pub(crate) fn increment_captured(
        &mut self,
        name: &[u8],
        base: &[u8],
        element: Option<&[u8]>,
        amount: Option<*mut TclObj>,
        legacy_amount: Option<tcl_cmd_core::native_increment::PreparedLegacyIncrementAmount>,
    ) -> Option<Code> {
        let dialect = self.native_invocation_dialect();
        if dialect.tcl_version.is_none() && legacy_amount.is_none() {
            return None;
        }
        // Jim dictionary-sugar receivers use their separate selected container owner.
        if dialect.tcl_version.is_none() && element.is_some() {
            return None;
        }
        let policy = dialect.native_rmw_read_policy(NativeRmwOperation::Increment)?;
        Some(self.increment_receiver(name, base, element, amount, legacy_amount, policy))
    }

    fn increment_receiver(
        &mut self,
        name: &[u8],
        base: &[u8],
        element: Option<&[u8]>,
        amount: Option<*mut TclObj>,
        legacy_amount: Option<tcl_cmd_core::native_increment::PreparedLegacyIncrementAmount>,
        policy: NativeRmwReadPolicy,
    ) -> Code {
        let captured = crate::vars::capture_variable_receiver(
            &mut self.frames.borrow_mut(),
            &mut self.namespaces.borrow_mut(),
            self.current_ns.get(),
            base,
            element,
        );
        let receiver = match captured {
            Ok(receiver) => receiver,
            Err(error) => return self.increment_receiver_error(name, base, error, policy),
        };
        let home = self.trace_identity(base);
        self.increment_retained_receiver(
            IncrementTarget {
                cached_sum: None,
                name,
                root: base,
                element,
                originals: None,
                slot: false,
            },
            (amount, legacy_amount),
            policy,
            (receiver, home),
        )
    }

    /// Generic C command entry selects the same original name cache and cell;
    /// the existing captured receiver kernel owns read/modify/write effects.
    pub(crate) fn increment_original_c_variable(
        &mut self,
        original: *mut TclObj,
        amount: Option<*mut TclObj>,
        legacy: Option<tcl_cmd_core::native_increment::PreparedLegacyIncrementAmount>,
    ) -> Code {
        self.increment_original_c_variable_with_sum(original, amount, legacy, None)
    }

    pub(crate) fn increment_original_c_variable_with_sum(
        &mut self,
        original: *mut TclObj,
        amount: Option<*mut TclObj>,
        legacy: Option<tcl_cmd_core::native_increment::PreparedLegacyIncrementAmount>,
        cached_sum: Option<(i64, i64)>,
    ) -> Code {
        use tcl_syntax::native_variable_name::NativeVariableNameLookupPurpose as Purpose;
        let mut originals = vec![original];
        originals.extend(amount);
        let arguments = match super::native_arguments::OriginalArguments::enter(self, &originals) {
            Ok(arguments) => arguments,
            Err(error) => return self.report_cmd_error(error),
        };
        let dialect = self.native_invocation_dialect();
        let Some(policy) = dialect.native_rmw_read_policy(NativeRmwOperation::Increment) else {
            return self.report_cmd_error(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "original C increment read policy",
                )
                .into(),
            );
        };
        // The generic modern C handler holds its actual amount before name
        // lookup. Legacy C84 has already consumed the amount into its recipe.
        let amount_owner = legacy.is_none().then(|| match amount {
            Some(amount) => Owned::retain(amount),
            None => Owned::fresh(obj::new_wide_int_obj(1)),
        });
        let code = (|| {
            let purpose = match policy {
                NativeRmwReadPolicy::RequireContents => Purpose::IncrementExisting,
                NativeRmwReadPolicy::InitialiseZero => Purpose::IncrementRead,
            };
            let reached = self.capture_original_c_variable_for(original, purpose);
            if let Err(error) = arguments.check() {
                return self.report_cmd_error(error);
            }
            let captured = match reached {
                Ok(captured) => captured,
                Err(code) => return self.increment_lookup_error(code, policy),
            };
            let code = self.increment_retained_receiver(
                IncrementTarget {
                    cached_sum,
                    name: &captured.root,
                    root: &captured.root,
                    element: captured.element.as_deref(),
                    originals: Some((Some(original), None, true)),
                    slot: false,
                },
                (amount_owner.as_ref().map(Owned::as_ptr).or(amount), legacy),
                policy,
                (captured.receiver, captured.home),
            );
            code
        })();
        drop(amount_owner);
        arguments.finish(code)
    }

    /// Execute an admitted indexed instruction against its physical compiled
    /// cell. Reporting bytes never repeat receiver lookup.
    pub(super) fn increment_original_compiled_target(
        &mut self,
        root: &[u8],
        element: Option<&[u8]>,
        slot: Option<usize>,
        originals: (Option<*mut TclObj>, Option<*mut TclObj>, bool),
        amount: *mut TclObj,
    ) -> Code {
        let dialect = self.native_invocation_dialect();
        let legacy = if let Some(protocol) = dialect.native_legacy_increment_protocol() {
            match tcl_cmd_core::native_increment::prepare_legacy_amount(
                &mut crate::value_ops::RuntimeLegacyIncrementAmountOps(self),
                protocol.recipe(),
                &amount,
            ) {
                Ok(amount) => Some(amount.in_place(true)),
                Err(error) => return self.report_cmd_error(error),
            }
        } else {
            None
        };
        if dialect.native_rmw_amount_validation(NativeRmwOperation::Increment)
            == Some(tcl_native_model::native_rmw::NativeRmwAmountValidation::BeforeRead)
            && legacy.is_none()
        {
            match tcl_syntax::value::ValueOps::int_add(self, None, &amount) {
                Ok(value) => drop(Owned::fresh(value)),
                Err(error) => return crate::value_ops::integer_error(self, error),
            }
        }
        let Some(policy) = dialect.native_rmw_read_policy(NativeRmwOperation::Increment) else {
            return self.report_cmd_error(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "native compiled increment policy",
                )
                .into(),
            );
        };
        let (original_name, original_element, combined) = originals;
        let captured = if let Some(slot) = slot {
            let element = match original_element
                .map(|value| {
                    tcl_syntax::value::ValueOps::native_string_bytes(self, &value)
                        .map(|bytes| bytes.to_vec())
                })
                .transpose()
            {
                Ok(element) => element,
                Err(error) => return self.report_cmd_error(error.into()),
            };
            let capture_result = crate::vars::capture_original_indexed_receiver(
                &mut self.frames.borrow_mut(),
                &mut self.namespaces.borrow_mut(),
                slot,
                element.clone(),
                // 8.4 does not make an array to read an element of.
                element.is_none() || policy != NativeRmwReadPolicy::RequireContents,
            );
            let capture_result = capture_result.and_then(|captured| {
                if let Some((_, home)) = &captured {
                    self.refuse_confined_receiver(
                        home,
                        tcl_syntax::native_variable_name::NativeVariableNameLookupPurpose::IncrementRead,
                    )?;
                }
                Ok(captured)
            });
            match capture_result {
                Ok(Some((receiver, home))) => {
                    super::native_variable_names::OriginalCVariableCapture {
                        receiver,
                        home,
                        root: root.to_vec(),
                        element,
                    }
                }
                Ok(None) => return self.no_such_variable(root, element.as_deref()),
                Err(error) => {
                    let target = IncrementTarget {
                        cached_sum: None,
                        name: root,
                        root,
                        element: element.as_deref(),
                        originals: Some(originals),
                        slot: true,
                    };
                    return self.increment_target_receiver_error(&target, error, policy);
                }
            }
        } else {
            let Some(original_name) = original_name else {
                return self.report_cmd_error(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "compiled increment original stack name",
                    )
                    .into(),
                );
            };
            let purpose = match policy {
                NativeRmwReadPolicy::RequireContents => {
                    tcl_syntax::native_variable_name::NativeVariableNameLookupPurpose::IncrementExisting
                }
                NativeRmwReadPolicy::InitialiseZero => {
                    tcl_syntax::native_variable_name::NativeVariableNameLookupPurpose::IncrementRead
                }
            };
            let captured = if combined {
                self.capture_original_c_variable_report(original_name, purpose)
            } else {
                self.capture_original_c_parts_report(original_name, original_element, purpose)
            };
            match captured {
                Ok(Some(captured)) => captured,
                Ok(None) => {
                    let code = self.no_such_variable(root, element);
                    return self.increment_lookup_error(code, policy);
                }
                Err(code) => return self.increment_lookup_error(code, policy),
            }
        };
        if dialect
            .tcl_version
            .is_some_and(|version| version >= tcl_dialect::TclVersion::V8_5)
        {
            captured
                .receiver
                .retain_original_element_key(original_element);
        }
        self.increment_retained_receiver(
            IncrementTarget {
                cached_sum: None,
                name: &captured.root,
                root: &captured.root,
                element: captured.element.as_deref(),
                originals: Some(originals),
                slot: slot.is_some(),
            },
            (Some(amount), legacy),
            policy,
            (captured.receiver, captured.home),
        )
    }

    fn increment_retained_receiver(
        &mut self,
        target: IncrementTarget<'_>,
        amounts: (
            Option<*mut TclObj>,
            Option<tcl_cmd_core::native_increment::PreparedLegacyIncrementAmount>,
        ),
        policy: NativeRmwReadPolicy,
        captured: (crate::frame::VariableReceiver, crate::vars::TraceHome),
    ) -> Code {
        let scope = match super::native_operation_currency::NativeOperationScope::enter(self) {
            Ok(scope) => scope,
            Err(first) => return self.refuse_native_execution(first),
        };
        let code = self.increment_retained_receiver_entered(
            target,
            amounts,
            policy,
            captured,
            scope.currency(),
        );
        match scope.currency().ensure_current_or_refuse() {
            Ok(()) => code,
            Err(first) => self.refuse_native_execution(first),
        }
    }

    fn increment_retained_receiver_entered(
        &mut self,
        target: IncrementTarget<'_>,
        amounts: (
            Option<*mut TclObj>,
            Option<tcl_cmd_core::native_increment::PreparedLegacyIncrementAmount>,
        ),
        policy: NativeRmwReadPolicy,
        captured: (crate::frame::VariableReceiver, crate::vars::TraceHome),
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Code {
        let base = target.root;
        let element = target.element;
        let (amount, legacy_amount) = amounts;
        let (receiver, home) = captured;
        if receiver.is_constant() && !receiver.is_element() {
            let name = match self.increment_reporting_name(&target) {
                Ok(name) => name,
                Err(code) => return code,
            };
            return self.original_c_increment_constant_error(&name);
        }
        let reported = if self.original_variable_trace_requires_name(&home, element, b"read")
            || self.original_variable_trace_requires_name(&home, element, b"write")
        {
            Some(match self.increment_reporting_name(&target) {
                Ok(name) => name,
                Err(code) => return code,
            })
        } else {
            None
        };
        let name = reported.as_deref().unwrap_or(target.name);
        let access = self.trace_access(name, base, element, &home, false);
        let read_error = match self.fire_var_trace_resolved(&home, &access, b"read") {
            Ok(outcome) => outcome.is_guest_error(),
            Err(first) => return self.refuse_native_execution(first),
        };
        if let Err(first) = currency.ensure_current_or_refuse() {
            return self.refuse_native_execution(first);
        }
        let current = if read_error {
            let reason = self
                .traces
                .borrow_mut()
                .pending_err
                .take()
                .unwrap_or_default();
            let code = self.var_trace_error(name, b"read", &reason);
            // From 8.5 the failed read counts as zero, but its error code stays.
            if policy == NativeRmwReadPolicy::RequireContents {
                return self.increment_read_error(code);
            }
            None
        } else {
            match receiver.read_initial() {
                Ok(value) => value,
                // Modern Tcl treats a failed fetch as zero, then reports the
                // actual captured receiver's failure at the store boundary.
                Err(_) if policy == NativeRmwReadPolicy::InitialiseZero => None,
                Err(error) => {
                    let code = self.increment_target_receiver_error(&target, error, policy);
                    return self.increment_read_error(code);
                }
            }
        };
        if current.is_none() && policy == NativeRmwReadPolicy::RequireContents {
            let failure = if receiver.is_element() {
                NativeRmwReadFailure::MissingElement
            } else {
                NativeRmwReadFailure::MissingVariable
            };
            let code = self.increment_target_read_failure(&target, failure, policy);
            return self.increment_read_error(code);
        }
        let default_amount = (amount.is_none() && legacy_amount.is_none())
            .then(|| Owned::fresh(obj::new_wide_int_obj(1)));
        let sum = if let Some(amount) = legacy_amount {
            let objects = match crate::value_ops::RuntimeLegacyIncrementObjects::selected(self) {
                Ok(objects) => objects,
                Err(error) => return self.report_cmd_error(error),
            };
            let original = current.map(crate::value_ops::RuntimeAppendValue::borrowed);
            let traced = [b"read".as_slice(), b"write", b"unset", b"array"]
                .iter()
                .any(|operation| {
                    self.original_variable_trace_requires_name(&home, element, operation)
                });
            let amount = if traced {
                amount.in_place(false)
            } else {
                amount
            };
            match tcl_cmd_core::native_increment::increment_legacy(
                &objects,
                original.as_ref(),
                amount,
            ) {
                Ok(value) => value,
                Err(error) => return self.report_cmd_error(error),
            }
        } else if self
            .native_invocation_dialect()
            .native_scalar_getter_protocol()
            .is_some_and(|protocol| protocol.supports_number_getter())
        {
            let objects = match crate::value_ops::RuntimeIncrementObjects::selected(self)
                .map(|objects| objects.with_cached_sum(target.cached_sum))
            {
                Ok(objects) => objects,
                Err(error) => return self.report_cmd_error(error),
            };
            let original = current.map(crate::value_ops::RuntimeAppendValue::borrowed);
            let amount = amount.unwrap_or_else(|| default_amount.as_ref().unwrap().as_ptr());
            let amount = crate::value_ops::RuntimeAppendValue::borrowed(amount);
            match tcl_cmd_core::native_increment::increment(&objects, original.as_ref(), &amount) {
                Ok(value) => value,
                Err(error) => return self.report_cmd_error(error),
            }
        } else {
            let amount = amount.unwrap_or_else(|| default_amount.as_ref().unwrap().as_ptr());
            match tcl_syntax::value::ValueOps::int_add(self, current.as_ref(), &amount) {
                Ok(value) => crate::value_ops::RuntimeAppendValue::retain(value),
                Err(error) => return crate::value_ops::integer_error(self, error),
            }
        };
        let stored = receiver.store(sum.as_ptr());
        drop(sum);
        if let Err(first) = currency.ensure_current_or_refuse() {
            return self.refuse_native_execution(first);
        }
        if let Err(error) = stored {
            return self.increment_target_receiver_error(&target, error, policy);
        }
        let traced = match self.fire_var_trace_resolved(&home, &access, b"write") {
            Ok(outcome) => outcome.is_guest_error(),
            Err(first) => return self.refuse_native_execution(first),
        };
        if let Err(first) = currency.ensure_current_or_refuse() {
            return self.refuse_native_execution(first);
        }
        if traced {
            return crate::builtins::var_error(self, name, VarError::TraceError);
        }
        match receiver.read() {
            Ok(Some(value)) => self.set_result(value),
            Ok(None) | Err(_) => self.set_result_bytes(b""),
        }
        Code::Ok
    }

    fn increment_reporting_name(&mut self, target: &IncrementTarget<'_>) -> Result<Vec<u8>, Code> {
        let Some(originals) = target.originals else {
            return Ok(target.name.to_vec());
        };
        let input =
            self.original_c_variable_reporting_input((target.root, target.element), originals)?;
        let Some(protocol) = self.native_c_variable_name_protocol() else {
            return Err(self.refuse_native_access(
                tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                    "compiled Increment C reporting protocol",
                ),
            ));
        };
        tcl_syntax::naming::report_native_c_variable_value_name(
            tcl_syntax::naming::NativeNameProtocol::C(protocol.version()),
            input.input(),
        )
        .map_err(|_| {
            self.refuse_native_access(
                tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                    "compiled Increment original reporting name",
                ),
            )
        })
    }

    /// 8.4 frames the error of an `incr` that cannot read its variable.
    fn increment_read_error(&mut self, code: Code) -> Code {
        if code == Code::Error && !self.host_refusal_pending() {
            self.append_frame_noline(
                tcl_cmd_core::native_increment::READING_VARIABLE_FRAME.as_bytes(),
            );
        }
        code
    }

    /// The same for a variable looked up by name, which only 8.4 requires to
    /// exist. A compiled local's failed lookup has no frame.
    fn increment_lookup_error(&mut self, code: Code, policy: NativeRmwReadPolicy) -> Code {
        if policy == NativeRmwReadPolicy::RequireContents {
            self.increment_read_error(code)
        } else {
            code
        }
    }

    fn increment_target_receiver_error(
        &mut self,
        target: &IncrementTarget<'_>,
        error: VarError,
        policy: NativeRmwReadPolicy,
    ) -> Code {
        let name = match self.increment_reporting_name(target) {
            Ok(name) => name,
            Err(code) => return code,
        };
        let code = self.increment_receiver_error(&name, target.root, error, policy);
        if target.slot && target.element.is_some() && error == VarError::IsScalar {
            let message = self.result_bytes();
            if self.runtime_version() >= tcl_dialect::TclVersion::V8_6 {
                return self.error_with_code(&message, b"TCL LOOKUP VARNAME");
            }
        }
        code
    }

    fn increment_target_read_failure(
        &mut self,
        target: &IncrementTarget<'_>,
        failure: NativeRmwReadFailure,
        policy: NativeRmwReadPolicy,
    ) -> Code {
        let name = match self.increment_reporting_name(target) {
            Ok(name) => name,
            Err(code) => return code,
        };
        self.increment_read_failure(&name, target.root, failure, policy)
    }

    fn increment_receiver_error(
        &mut self,
        name: &[u8],
        base: &[u8],
        error: VarError,
        policy: NativeRmwReadPolicy,
    ) -> Code {
        let failure = match error {
            VarError::DeletedArray => NativeRmwReadFailure::RetiredArray,
            VarError::DeletedNamespace => NativeRmwReadFailure::RetiredNamespace,
            VarError::IsArray => NativeRmwReadFailure::ArrayValue,
            VarError::IsScalar => NativeRmwReadFailure::NonArrayElement,
            VarError::NoSuchNamespace => NativeRmwReadFailure::MissingNamespace,
            _ => return crate::builtins::var_error(self, name, error),
        };
        self.increment_read_failure(name, base, failure, policy)
    }

    fn increment_read_failure(
        &mut self,
        name: &[u8],
        base: &[u8],
        failure: NativeRmwReadFailure,
        policy: NativeRmwReadPolicy,
    ) -> Code {
        let message = policy.failure_message_bytes(name, failure);
        match self
            .native_invocation_dialect()
            .native_rmw_failure_error_code(name, base, failure)
        {
            Some(code) => {
                let code = rmw_error_code(self, code);
                self.error_with_code(&message, &code)
            }
            None => self.set_error(&message),
        }
    }
}

fn rmw_error_code(
    interp: &Interp,
    code: tcl_native_model::native_rmw::NativeRmwFailureErrorCode,
) -> Vec<u8> {
    use tcl_native_model::native_rmw::NativeRmwFailureErrorCode as Code;
    match code {
        Code::None => b"NONE".to_vec(),
        Code::WriteVariable => b"TCL WRITE VARNAME".to_vec(),
        Code::LookupVariable(name) => {
            let words = [b"TCL".as_slice(), b"LOOKUP", b"VARNAME", name.as_slice()];
            let objects: Vec<_> = words
                .iter()
                .map(|word| Owned::fresh(super::new_string(word)))
                .collect();
            let pointers: Vec<_> = objects.iter().map(Owned::as_ptr).collect();
            let list = Owned::fresh(interp.new_list_object(&pointers));
            super::obj_bytes(list.as_ptr())
        }
    }
}
