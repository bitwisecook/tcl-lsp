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

//! Original error-variable storage and native global-name publication.

use super::{new_string, Interp, TraceAccess, GLOBAL};
use crate::obj;
use tcl_registry::special_vars::ErrorVariableDialect;
use tcl_registry::special_vars::{NativeErrorStorageVariable as Variable, NativeErrorVariableRead};
use tcl_syntax::value::ValueError;

type OriginalErrorString<'a, E> =
    &'a dyn Fn(*mut obj::TclObj, &dyn Fn() -> Result<(), E>) -> Result<std::rc::Rc<[u8]>, E>;

#[cfg(test)]
mod jim_captured_error_code_tests;
#[cfg(test)]
mod jim_global_getter_tests;
#[cfg(test)]
mod jim_global_key_tests;

/// The one reached Jim global getter, retained without a native object hold.
/// Missing data does not establish variable absence or normal completion.
pub(crate) struct OriginalJimErrorCodeCapture {
    arguments: super::native_arguments::OriginalArguments,
    frame: super::native_arguments::OriginalArgumentFrame,
    original: Option<obj::NativeObjectLifetime>,
}

impl OriginalJimErrorCodeCapture {
    pub(crate) fn check_context(&self, actual: &Interp) -> Result<(), tcl_cmd_core::CmdError> {
        self.frame.check(actual, &self.arguments)
    }

    pub(crate) fn original(
        &self,
        actual: &Interp,
    ) -> Result<Option<*mut obj::TclObj>, tcl_cmd_core::CmdError> {
        self.check_context(actual)?;
        let original = self
            .original
            .as_ref()
            .map(obj::NativeObjectLifetime::checked_ptr)
            .transpose()
            .map_err(|error| self.arguments.retain_refusal(error.into()))?;
        self.arguments.check_for(actual)?;
        Ok(original)
    }

    pub(crate) fn retain_for_receipt(
        &self,
        actual: &Interp,
    ) -> Result<Option<obj::Owned>, tcl_cmd_core::CmdError> {
        let retained = self.original(actual)?.map(obj::Owned::retain);
        self.original(actual)?;
        Ok(retained)
    }
}

#[derive(Default, Clone)]
pub(super) struct NativeErrorObjects {
    pub(super) info: Option<obj::Owned>,
    pub(super) info_len: usize,
    pub(super) code: Option<obj::Owned>,
    pub(super) legacy_copy: bool,
    pub(super) global_code_set: bool,
    info_retirement: Option<std::rc::Rc<NativeErrorObjectRetirement>>,
    code_retirement: Option<std::rc::Rc<NativeErrorObjectRetirement>>,
}

/// A raw role during the real decrement, without a native object reference.
/// Its allocation lease cannot revive a retired header or authorise a getter.
struct NativeErrorObjectRetirement {
    _original: obj::NativeObjectLifetime,
    active: std::cell::Cell<bool>,
}

/// These selected workers decrement the old header before clearing its role.
/// Generic byte-authored state replacement keeps its distinct publication order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NativeErrorObjectRetirementPurpose {
    OriginalSetter,
    SelectedReset,
}

impl NativeErrorObjects {
    fn retirement(&self, variable: Variable) -> &Option<std::rc::Rc<NativeErrorObjectRetirement>> {
        match variable {
            Variable::ErrorInfo => &self.info_retirement,
            Variable::ErrorCode => &self.code_retirement,
        }
    }

    fn retirement_mut(
        &mut self,
        variable: Variable,
    ) -> &mut Option<std::rc::Rc<NativeErrorObjectRetirement>> {
        match variable {
            Variable::ErrorInfo => &mut self.info_retirement,
            Variable::ErrorCode => &mut self.code_retirement,
        }
    }
}

pub(super) struct NativeGlobalErrorFlags {
    in_progress: bool,
    already_logged: bool,
    code_set: bool,
}

pub(super) struct NativeErrorTraceState {
    currency: super::native_operation_currency::SavedNativeOperationCurrency,
    originals: NativeErrorObjects,
    info: Option<Vec<u8>>,
    code: Vec<u8>,
    explicit: bool,
    logged: bool,
    primitive_getter: Option<Box<tcl_syntax::scalar_getter::NativeScalarGetterError>>,
    expression_error_stage:
        Option<Box<tcl_native_model::native_expression_error::NativeExpressionErrorStage>>,
}

impl Interp {
    /// Temporary opt-in test observer. Reads retained fields only, never variables or objects.
    #[cfg(test)]
    pub(crate) fn observe_c84_error_episode(&self, stage: &str, outcome: Option<bool>) {
        if std::env::var("TCL_LSP_RUNTIME_C84_EPISODE_DIAGNOSTIC").as_deref()
            != Ok("c84-episode-v1")
        {
            return;
        }
        let Ok(exc) = self.exc.try_borrow() else {
            eprintln!("\nZZ_C84_EPISODE stage={stage} exception_borrow_unavailable=true");
            return;
        };
        eprintln!(
            "\nZZ_C84_EPISODE stage={stage} owner={:p} epoch={:?} runtime={:?} result={:p} info_present={} info_len={:?} code={:?} legacy_copy={} global_code_set={} already_logged={} private_info={} private_code={} native_cells={:?} outcome={outcome:?}",
            std::rc::Rc::as_ptr(&self.0),
            self.native_operation_context_epoch.get(),
            self.runtime_version.get(),
            self.result.get(),
            exc.info.is_some(),
            exc.info.as_ref().map(Vec::len),
            exc.code,
            exc.native.legacy_copy,
            exc.native.global_code_set,
            exc.already_logged,
            exc.native.info.is_some(),
            exc.native.code.is_some(),
            self.native_error_cells.try_borrow().ok().map(|cells| cells.len()),
        );
    }

    pub(crate) fn capture_original_jim_error_code(
        &mut self,
    ) -> Result<OriginalJimErrorCodeCapture, tcl_cmd_core::CmdError> {
        let arguments = super::native_arguments::OriginalArguments::enter(self, &[])?;
        let frame = super::native_arguments::OriginalArgumentFrame::capture(self);
        let reached = self.read_original_jim_global_error_code();
        frame.check(self, &arguments)?;
        let original = reached.map_err(|_| {
            tcl_cmd_core::CmdError::from_execution_refusal(
                self.native_execution_refusal().unwrap_or_else(|| {
                    self.refuse_completion_value_access(ValueError::CommandProtocolUnavailable(
                        "original Jim error-code capture getter",
                    ))
                }),
            )
        })?;
        let original = original
            .map(|original| {
                obj::check_native_liveness(original)?;
                Ok(obj::NativeObjectLifetime::retain(original))
            })
            .transpose()
            .map_err(|error: ValueError| arguments.retain_refusal(error.into()))?;
        let captured = OriginalJimErrorCodeCapture {
            arguments,
            frame,
            original,
        };
        captured.original(self)?;
        Ok(captured)
    }

    /// JimCatchTryHelper uses the original name created in the actual top frame.
    pub(crate) fn reset_original_jim_catch_error_code(&mut self) -> Result<(), super::Code> {
        if self
            .native_invocation_dialect()
            .native_jim_lookup_protocol()
            .is_none()
        {
            return Err(self.report_cmd_error(
                ValueError::CommandProtocolUnavailable("original Jim global error-code setter")
                    .into(),
            ));
        }
        let none = obj::Owned::fresh(new_string(b"NONE"));
        self.assign_original_jim_global_error_code(none.as_ptr())
    }

    /// Jim_SetGlobalVariableStr constructs the bare name in the actual top frame.
    pub(crate) fn assign_original_jim_global_error_code(
        &mut self,
        value: *mut obj::TclObj,
    ) -> Result<(), super::Code> {
        if self
            .native_invocation_dialect()
            .native_jim_lookup_protocol()
            .is_none()
        {
            return Err(self.report_cmd_error(
                ValueError::CommandProtocolUnavailable("original Jim global error-code setter")
                    .into(),
            ));
        }
        let caller = super::native_arguments::OriginalArgumentFrame::capture(self);
        let reached = self.with_event_global_frame(|actual| {
            if actual.frames.borrow().current_frame_index() != 0 {
                return Err(actual.report_cmd_error(
                    ValueError::CommandProtocolUnavailable("original Jim top variable frame")
                        .into(),
                ));
            }
            let name = obj::Owned::fresh(new_string(
                tcl_registry::special_vars::NativeBootstrapVariable::ErrorCode
                    .name()
                    .as_bytes(),
            ));
            actual.assign_original_named_variable(name.as_ptr(), value)
        });
        caller
            .check_frame(self)
            .map_err(|error| self.report_cmd_error(error.into()))?;
        reached
    }

    /// A failed quiet read yields no value; it establishes no variable absence.
    pub(crate) fn read_original_jim_global_error_code(
        &mut self,
    ) -> Result<Option<*mut obj::TclObj>, super::Code> {
        if self
            .native_invocation_dialect()
            .native_jim_lookup_protocol()
            .is_none()
        {
            return Err(self.report_cmd_error(
                ValueError::CommandProtocolUnavailable("original Jim global error-code getter")
                    .into(),
            ));
        }
        let caller = super::native_arguments::OriginalArgumentFrame::capture(self);
        let reached = self.with_event_global_frame(|actual| {
            if actual.frames.borrow().current_frame_index() != 0 {
                return Err(actual.report_cmd_error(
                    ValueError::CommandProtocolUnavailable("original Jim top variable frame")
                        .into(),
                ));
            }
            let name = obj::Owned::fresh(new_string(
                tcl_registry::special_vars::NativeBootstrapVariable::ErrorCode
                    .name()
                    .as_bytes(),
            ));
            match actual.read_original_named_variable_reported(
                name.as_ptr(),
                super::native_jim_lookup::OriginalJimVariableReport::Silent,
            ) {
                Ok(value) => Ok(Some(value)),
                Err(code) if actual.host_refusal_pending() => Err(code),
                Err(_) => Ok(None),
            }
        });
        caller
            .check_frame(self)
            .map_err(|error| self.report_cmd_error(error.into()))?;
        reached
    }

    pub(super) fn uses_c84_global_error_info(&self) -> bool {
        self.native_invocation_dialect()
            .native_error_log_protocol()
            .is_some_and(
                tcl_native_model::native_error_log::NativeErrorLogProtocol::resets_global_error_episode,
            )
    }

    /// Clear C8.4's error-in-progress, already-logged and error-code-set state.
    /// No global variable setter or header publication belongs to this reset.
    pub(super) fn reset_native_global_error_episode(&self) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        if self.uses_c84_global_error_info() {
            let _ = self.replace_exception_state_checked(
                scope.currency(),
                super::ExceptionState::default(),
            );
        }
    }

    pub(super) fn reset_native_global_error_episode_using(
        &self,
        stage: super::native_variable_names::OriginalCNameStage<'_>,
    ) -> Result<(), tcl_cmd_core::CmdError> {
        self.check_original_c_name_stage(stage)?;
        let scope = super::native_operation_currency::NativeOperationScope::enter(self)?;
        if self.uses_c84_global_error_info() {
            self.replace_exception_state_using(
                scope.currency(),
                super::ExceptionState::default(),
                stage,
            )?;
        }
        self.check_original_c_name_stage(stage)
    }

    /// Tcl 8.4 CallVarTraces saves only these error-episode flag bits.
    pub(super) fn capture_native_global_error_flags(&self) -> Option<NativeGlobalErrorFlags> {
        self.uses_c84_global_error_info().then(|| {
            let exc = self.exc.borrow();
            NativeGlobalErrorFlags {
                in_progress: exc.native.legacy_copy,
                already_logged: exc.already_logged,
                code_set: exc.native.global_code_set,
            }
        })
    }

    /// Successful C8.4 trace chains OR the original flags into current state;
    /// globals and projected completion data retain their independent owners.
    pub(super) fn restore_native_global_error_flags(&self, saved: Option<NativeGlobalErrorFlags>) {
        if let Some(saved) = saved {
            let mut exc = self.exc.borrow_mut();
            exc.native.legacy_copy |= saved.in_progress;
            exc.already_logged |= saved.already_logged;
            exc.native.global_code_set |= saved.code_set;
        }
    }

    pub(super) fn save_native_error_trace_state(&self) -> Option<NativeErrorTraceState> {
        self.native_invocation_dialect()
            .native_error_variable_protocol()?;
        Some(self.save_error_trace_state())
    }

    /// The error state an execution trace keeps for its command. 8.4 holds it
    /// in the interpreter's flags (`saveInterpFlags`).
    pub(super) fn save_execution_trace_error_state(&self) -> Option<NativeErrorTraceState> {
        self.save_native_error_trace_state().or_else(|| {
            self.uses_c84_global_error_info()
                .then(|| self.save_error_trace_state())
        })
    }

    fn save_error_trace_state(&self) -> NativeErrorTraceState {
        let currency =
            super::native_operation_currency::SavedNativeOperationCurrency::capture(self);
        let exc = self.exc.borrow();
        NativeErrorTraceState {
            currency,
            originals: exc.native.clone(),
            info: exc.info.clone(),
            code: exc.code.clone(),
            explicit: exc.code_explicit,
            logged: exc.already_logged,
            primitive_getter: exc.primitive_getter.clone(),
            expression_error_stage: exc.expression_error_stage.clone(),
        }
    }

    /// Reports the error in progress below the trace that `saved` holds.
    pub(super) fn keep_error_trace(&self, saved: &NativeErrorTraceState) {
        if saved.info.is_none() {
            return;
        }
        let mut exc = self.exc.borrow_mut();
        exc.native.info = saved.originals.info.clone();
        exc.native.info_len = saved.originals.info_len;
        exc.info.clone_from(&saved.info);
        exc.already_logged = saved.logged;
    }

    pub(super) fn restore_native_error_trace_state(
        &self,
        saved: NativeErrorTraceState,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        // Saved-state settlement is mandatory after the callback even when its
        // original entered operation has already refused. Preserve that cause
        // before retiring any current owner, then check again after cleanup.
        let cleanup = super::native_operation_currency::NativeOperationScope::enter_saved_cleanup(
            &saved.currency,
            self,
        )?;
        let retired = {
            let mut exc = self.exc.borrow_mut();
            // Tcl_RestoreInterpState restores ERR_ALREADY_LOGGED, not ERR_LEGACY_COPY.
            let copy = exc.native.legacy_copy;
            let retired = std::mem::replace(&mut exc.native, saved.originals);
            // 8.4 restores every flag, the mark that `::errorInfo` holds the
            // error in progress included.
            if !self.uses_c84_global_error_info() {
                exc.native.legacy_copy = copy;
            }
            exc.info = saved.info;
            exc.code = saved.code;
            exc.code_explicit = saved.explicit;
            exc.already_logged = saved.logged;
            exc.primitive_getter = saved.primitive_getter;
            exc.expression_error_stage = saved.expression_error_stage;
            retired
        };
        drop(retired);
        cleanup.check()
    }

    /// C84 SaveResult restoration must reset the reached current episode even
    /// when its callback has refused. This supplies no continuation permission.
    pub(super) fn settle_native_global_error_episode(&self) {
        if self.uses_c84_global_error_info() {
            let retired = self.exc.replace(super::ExceptionState::default());
            drop(retired);
        }
    }

    pub(super) fn install_native_error_variable_traces(&mut self) {
        let _ = self.install_native_error_variable_traces_checked();
    }

    pub(super) fn install_native_error_variable_traces_checked(
        &mut self,
    ) -> Result<(), super::Code> {
        if self
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_none()
        {
            return Ok(());
        }
        for variable in [Variable::ErrorInfo, Variable::ErrorCode] {
            self.install_native_error_variable_trace_checked(variable)?;
        }
        Ok(())
    }

    pub(super) fn install_native_error_variable_trace(&mut self, variable: Variable) {
        let _ = self.install_native_error_variable_trace_checked(variable);
    }

    fn install_native_error_variable_trace_checked(
        &mut self,
        variable: Variable,
    ) -> Result<(), super::Code> {
        let scope = super::native_operation_currency::NativeOperationScope::enter(self)
            .map_err(|first| self.refuse_native_execution(first))?;
        let name = variable.global_name().as_bytes();
        let allocated = self.prepare_trace_registration(name, None, None);
        scope
            .currency()
            .ensure_current_or_refuse()
            .map_err(|first| self.refuse_native_execution(first))?;
        let allocated = allocated.map_err(|error| crate::builtins::var_error(self, name, error));
        let home = self.checked_bootstrap_outcome(scope.currency(), allocated)?;
        scope
            .currency()
            .ensure_current_or_refuse()
            .map_err(|first| self.refuse_native_execution(first))?;
        if let Some(id) = home.binding_id {
            let mut cells = self.native_error_cells.borrow_mut();
            cells.retain(|(kind, _)| *kind != variable);
            cells.push((variable, id));
        }
        scope
            .currency()
            .ensure_current_or_refuse()
            .map_err(|first| self.refuse_native_execution(first))?;
        Ok(())
    }

    pub(super) fn native_error_variable_at(
        &self,
        home: &crate::vars::TraceHome,
    ) -> Option<Variable> {
        if home.ns != Some(GLOBAL) || home.level.is_some() || home.link_elem.is_some() {
            return None;
        }
        let id = home.binding_id?;
        self.native_error_cells
            .borrow()
            .iter()
            .find_map(|(kind, registered)| (*registered == id).then_some(*kind))
    }

    pub(super) fn fire_native_error_variable_trace(
        &mut self,
        home: &crate::vars::TraceHome,
        access: &TraceAccess,
        op: &[u8],
    ) {
        let Some(protocol) = self
            .native_invocation_dialect()
            .native_error_variable_protocol()
        else {
            return;
        };
        let Some(variable) = self.native_error_variable_at(home) else {
            return;
        };
        if access.match_elem.is_some() || !access.whole_array {
            return;
        }
        if op == b"unset" {
            self.install_native_error_variable_trace(variable);
            return;
        }
        if op != b"read" {
            return;
        }
        let name = variable.global_name().as_bytes();
        if self.check_native_error_object_readable(variable).is_err() {
            return;
        }
        let defined = match self.read_captured_byte_variable(GLOBAL, None, name, None, false) {
            Ok(value) => value.is_some(),
            Err(_) => return,
        };
        let value = {
            let exc = self.exc.borrow();
            let private = match variable {
                Variable::ErrorCode => &exc.native.code,
                Variable::ErrorInfo => &exc.native.info,
            };
            match protocol.read(exc.native.legacy_copy, private.is_some(), defined) {
                NativeErrorVariableRead::CopyPrivate => private.clone(),
                NativeErrorVariableRead::DefineEmpty => Some(obj::Owned::fresh(new_string(b""))),
                NativeErrorVariableRead::Preserve => None,
            }
        };
        if let Some(value) = value {
            // The outer read trace marks this cell active: the intrinsic's
            // ObjSetVar2 cannot recursively run traces on the same cell.
            let _ = self.store_captured_byte_variable(GLOBAL, None, name, None, value.as_ptr());
        }
    }

    fn native_default_error_code(&self, bytes: &[u8]) -> obj::Owned {
        let protocol = self
            .invocation_string_protocol()
            .expect("native private error code issuer");
        let words = tcl_syntax::list::split_native_list_bytes(bytes, protocol)
            .expect("structured native error classification list");
        let owners: Vec<_> = words
            .into_iter()
            .map(|word| obj::Owned::fresh(new_string(&word)))
            .collect();
        let pointers: Vec<_> = owners.iter().map(obj::Owned::as_ptr).collect();
        obj::Owned::fresh(crate::list::new_list_obj_native(&pointers, protocol))
    }

    /// Refuse semantic access to a header in its actual decr/free stage.
    /// The raw retirement role is not an absent guest value or an owned value.
    pub(super) fn check_native_error_object_readable(
        &self,
        variable: Variable,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        let retiring = self
            .exc
            .borrow()
            .native
            .retirement(variable)
            .as_ref()
            .is_some_and(|role| role.active.get());
        if retiring {
            return Err(self.clone().refuse_completion_value_access(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "retiring private error header",
                ),
            ));
        }
        Ok(())
    }

    /// Complete one selected old-header decrement outside the exception borrow.
    /// OriginalSetter checks before retirement; SelectedReset also completes
    /// the reached setter's mandatory cleanup under its retained first cause.
    pub(super) fn retire_native_error_object_checked(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        variable: Variable,
        purpose: NativeErrorObjectRetirementPurpose,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        let reached = currency.ensure_current_or_refuse();
        if purpose == NativeErrorObjectRetirementPurpose::OriginalSetter && reached.is_err() {
            return reached;
        }
        self.check_native_error_object_readable(variable)?;
        let original = {
            let exc = self.exc.borrow();
            match variable {
                Variable::ErrorInfo => &exc.native.info,
                Variable::ErrorCode => &exc.native.code,
            }
            .as_ref()
            .map(obj::Owned::as_ptr)
        };
        let Some(original) = original else {
            currency.ensure_current_or_refuse()?;
            return reached;
        };
        obj::check_native_liveness(original)
            .map_err(|error| self.clone().refuse_completion_value_access(error))?;
        let role = std::rc::Rc::new(NativeErrorObjectRetirement {
            _original: obj::NativeObjectLifetime::retain(original),
            active: std::cell::Cell::new(true),
        });
        let retired = {
            let mut exc = self.exc.borrow_mut();
            let retired = match variable {
                Variable::ErrorInfo => exc.native.info.take(),
                Variable::ErrorCode => exc.native.code.take(),
            };
            *exc.native.retirement_mut(variable) = Some(role.clone());
            retired
        };
        // The actual native +1 is decremented here. During a free callback the
        // descriptor keeps only the allocation and the selected raw field role.
        drop(retired);
        role.active.set(false);
        let (same, displaced, replaced) = {
            let mut exc = self.exc.borrow_mut();
            let same = exc
                .native
                .retirement(variable)
                .as_ref()
                .is_some_and(|current| std::rc::Rc::ptr_eq(current, &role));
            let displaced = if same {
                exc.native.retirement_mut(variable).take()
            } else {
                None
            };
            let replaced = match variable {
                Variable::ErrorInfo => exc.native.info.is_some(),
                Variable::ErrorCode => exc.native.code.is_some(),
            };
            (same, displaced, replaced)
        };
        drop(displaced);
        drop(role);
        currency.ensure_current_or_refuse()?;
        reached?;
        if !same || replaced {
            return Err(self.clone().refuse_completion_value_access(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "private error retirement role replaced during callback",
                ),
            ));
        }
        Ok(())
    }

    /// Raw header-only observer for the selected field's actual decrement.
    /// The pointer grants no getter, retain, cache access or owned-value role.
    #[cfg(test)]
    pub(super) fn native_error_header_for_observation(
        &self,
        variable: Variable,
    ) -> Option<*mut obj::TclObj> {
        let exc = self.exc.borrow();
        if let Some(role) = exc
            .native
            .retirement(variable)
            .as_ref()
            .filter(|role| role.active.get())
        {
            return Some(role._original.as_ptr());
        }
        match variable {
            Variable::ErrorInfo => &exc.native.info,
            Variable::ErrorCode => &exc.native.code,
        }
        .as_ref()
        .map(obj::Owned::as_ptr)
    }

    /// Replace one genuine private owner and complete its retirement before
    /// the next getter or field publication. This supplies no object authority.
    fn check_native_error_stage<E>(
        &self,
        stage: Option<&dyn Fn() -> Result<(), E>>,
    ) -> Result<(), E> {
        match stage {
            Some(check) => check(),
            None => Ok(()),
        }
    }

    pub(super) fn replace_native_error_object_checked(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        variable: Variable,
        original: Option<obj::Owned>,
        info_len: Option<usize>,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        self.replace_native_error_object_using(currency, variable, original, info_len, None)
    }

    pub(super) fn replace_native_error_object_using<
        E: From<tcl_runtime_api::NativeExecutionError>,
    >(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        variable: Variable,
        original: Option<obj::Owned>,
        info_len: Option<usize>,
        stage: Option<&dyn Fn() -> Result<(), E>>,
    ) -> Result<(), E> {
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)?;
        self.check_native_error_object_readable(variable)
            .map_err(E::from)?;
        let published = original
            .as_ref()
            .map(|value| obj::NativeObjectLifetime::retain(value.as_ptr()));
        let retired = {
            let mut exc = self.exc.borrow_mut();
            match variable {
                Variable::ErrorInfo => {
                    if let Some(length) = info_len {
                        exc.native.info_len = length;
                    }
                    std::mem::replace(&mut exc.native.info, original)
                }
                Variable::ErrorCode => std::mem::replace(&mut exc.native.code, original),
            }
        };
        drop(retired);
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)?;
        if let Some(published) = published {
            self.check_native_error_object(currency, variable, &published)
                .map_err(E::from)?;
            drop(published);
        } else {
            let present = {
                let exc = self.exc.borrow();
                match variable {
                    Variable::ErrorInfo => exc.native.info.is_some(),
                    Variable::ErrorCode => exc.native.code.is_some(),
                }
            };
            if present {
                return Err(E::from(self.clone().refuse_completion_value_access(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "cleared native error field replaced during retirement",
                    ),
                )));
            }
        }
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)
    }

    /// Check the actual private role after an original getter's callback.
    /// Its allocation lease changes no native sharing or reference count.
    pub(super) fn check_native_error_object(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        variable: Variable,
        original: &obj::NativeObjectLifetime,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        currency.ensure_current_or_refuse()?;
        self.check_native_error_object_readable(variable)?;
        obj::check_native_liveness(original.as_ptr())
            .map_err(|error| self.clone().refuse_completion_value_access(error))?;
        let current = {
            let exc = self.exc.borrow();
            match variable {
                Variable::ErrorInfo => &exc.native.info,
                Variable::ErrorCode => &exc.native.code,
            }
            .as_ref()
            .map(obj::Owned::as_ptr)
        };
        if current != Some(original.as_ptr()) {
            let first =
                tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                    "native error object replaced during access",
                );
            self.clone().refuse_native_access(first);
            return Err(self
                .native_execution_refusal()
                .expect("retained original cause"));
        }
        Ok(())
    }

    /// Retain the supplied operand at its real private-field stage, then reach
    /// the original info getter after displaced-owner cleanup, without a borrow.
    pub(crate) fn retain_native_error_option_checked(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        info: bool,
        original: *mut obj::TclObj,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        self.retain_native_error_option_using(
            currency,
            info,
            original,
            &|| Ok(()),
            &|value, current| {
                self.native_object_string_bytes_using(value, current, &|error| {
                    self.clone().refuse_completion_value_access(error)
                })
            },
            &|error| self.clone().refuse_completion_value_access(error),
        )
    }

    /// Same actual private-field reference/retirement/getter stages, retaining
    /// the original caller's full error channel and independent frame/backing.
    pub(super) fn retain_native_error_option_using<E>(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        info: bool,
        original: *mut obj::TclObj,
        extra: &dyn Fn() -> Result<(), E>,
        string: OriginalErrorString<'_, E>,
        refuse: &dyn Fn(ValueError) -> E,
    ) -> Result<(), E>
    where
        E: From<tcl_runtime_api::NativeExecutionError>,
    {
        currency.ensure_current_or_refuse()?;
        extra()?;
        if self
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_none()
        {
            return Ok(());
        }
        obj::check_native_liveness(original).map_err(refuse)?;
        let lifetime = obj::NativeObjectLifetime::retain(original);
        let variable = if info {
            Variable::ErrorInfo
        } else {
            Variable::ErrorCode
        };
        self.replace_native_error_object_checked(
            currency,
            variable,
            Some(obj::Owned::retain(original)),
            None,
        )?;
        extra()?;
        if info {
            let current = || {
                self.check_native_error_object(currency, variable, &lifetime)?;
                extra()
            };
            let bytes = string(lifetime.as_ptr(), &current);
            current()?;
            let bytes = bytes?;
            self.exc.borrow_mut().native.info_len = bytes.len();
        }
        drop(lifetime);
        currency.ensure_current_or_refuse()?;
        extra()
    }

    #[cfg(test)]
    pub(crate) fn retain_native_error_option(&self, info: bool, original: *mut obj::TclObj) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        let _ = self.retain_native_error_option_checked(scope.currency(), info, original);
    }

    /// C8.4's Tcl_SetObjErrorCode publishes the borrowed original globally
    /// before marking ERROR_CODE_SET. The global cell owns its actual role.
    pub(crate) fn publish_original_c84_error_code(&mut self, original: *mut obj::TclObj) {
        if !self.uses_c84_global_error_info() {
            return;
        }
        self.store_c84_global(Variable::ErrorCode, original);
        // Tcl_SetObjErrorCode ignores setter failure and sets this flag after
        // the actual callback, independently of projected -errorcode bytes.
        self.exc.borrow_mut().native.global_code_set = true;
    }

    /// C8.4's `TclTransferResult` stores a child's `errorInfo` and `errorCode`
    /// in the target's globals and leaves the error in progress there.
    pub(super) fn publish_c84_child_error(&mut self) {
        if !self.uses_c84_global_error_info() {
            return;
        }
        if self.exc.borrow().info.is_some() {
            self.publish_c84_return_error();
        }
    }

    /// C8.4's `TclUpdateReturnInfo` stores a returned error's `-errorcode`, and
    /// its `-errorinfo` when it has one. An error without one starts
    /// `errorInfo` from its message at the first command logged.
    pub(super) fn publish_c84_return_error(&mut self) {
        let (info, code) = {
            let exc = self.exc.borrow();
            let code = if exc.code.is_empty() && !exc.code_explicit {
                b"NONE".to_vec()
            } else {
                exc.code.clone()
            };
            (exc.info.clone(), code)
        };
        if let Some(info) = &info {
            let original = obj::Owned::fresh(new_string(info));
            self.store_c84_global(Variable::ErrorInfo, original.as_ptr());
        }
        {
            let mut exc = self.exc.borrow_mut();
            exc.native.info_len = info.as_ref().map_or(0, Vec::len);
            exc.native.legacy_copy = info.is_some();
        }
        let original = obj::Owned::fresh(new_string(&code));
        self.publish_original_c84_error_code(original.as_ptr());
    }

    fn store_c84_global(&mut self, variable: Variable, original: *mut obj::TclObj) {
        let global = variable.global_name().as_bytes();
        let stored = self.store_captured_byte_variable(GLOBAL, None, global, None, original);
        if stored.is_ok() && self.has_variable_traces() {
            let home = self.trace_identity(global);
            let bare = variable.simple_name().as_bytes();
            let access = self.trace_access(bare, bare, None, &home, false);
            if let Err(first) = self.fire_var_trace_resolved(&home, &access, b"write") {
                self.refuse_native_execution(first);
            }
        }
    }

    /// A nonempty C8.4 error info argument extends the current result through
    /// AddObjErrorInfo before the explicit code and final message setters.
    pub(crate) fn publish_c84_error_command_info(
        &mut self,
        info: &[u8],
        code: &[u8],
    ) -> Result<bool, tcl_runtime_api::NativeExecutionError> {
        if !self.uses_c84_global_error_info() {
            return Ok(false);
        }
        let scope = super::native_operation_currency::NativeOperationScope::enter(self)?;
        self.set_error_state(code);
        scope.currency().ensure_current_or_refuse()?;
        let original = obj::NativeObjectLifetime::retain(self.result.get());
        let reached = self.completion_result_bytes_checked();
        self.check_c84_error_info_result(scope.currency(), &original)?;
        let mut bytes = reached?;
        bytes.extend_from_slice(info);
        self.exc.borrow_mut().info = Some(bytes);
        let updated = self.update_native_error_info_checked(scope.currency());
        drop(original);
        scope.currency().ensure_current_or_refuse()?;
        updated?;
        self.exc.borrow_mut().already_logged = true;
        Ok(true)
    }

    pub(super) fn replace_native_error_code(&mut self, bytes: &[u8]) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        let _ = self.replace_native_error_code_checked(scope.currency(), bytes);
    }

    pub(super) fn replace_native_error_code_checked(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        bytes: &[u8],
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        self.replace_native_error_code_using(currency, bytes, None)
    }

    pub(super) fn replace_native_error_code_using<
        E: From<tcl_runtime_api::NativeExecutionError>,
    >(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        bytes: &[u8],
        stage: Option<&dyn Fn() -> Result<(), E>>,
    ) -> Result<(), E> {
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)?;
        if self.uses_c84_global_error_info() {
            let original = obj::Owned::fresh(new_string(bytes));
            self.publish_original_c84_error_code(original.as_ptr());
            // The selected C84 setter settles its flag even after a reached
            // callback refusal. Classify only after that mandatory settlement
            // and temporary retirement, retaining the original first cause.
            let first = self.check_native_error_stage(stage);
            drop(original);
            let after = self.check_native_error_stage(stage);
            first?;
            after?;
            return currency.ensure_current_or_refuse().map_err(E::from);
        }
        if self
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_some()
        {
            let original = self.native_default_error_code(bytes);
            self.replace_native_error_object_using(
                currency,
                Variable::ErrorCode,
                Some(original),
                None,
                stage,
            )?;
        }
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)
    }

    /// Publish the complete new state before retiring its genuine old owners.
    /// No exception borrow survives a native header's destructor callback.
    pub(super) fn replace_exception_state_checked(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        state: super::ExceptionState,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        self.replace_exception_state_using(currency, state, None)
    }

    pub(super) fn replace_exception_state_using<E: From<tcl_runtime_api::NativeExecutionError>>(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        state: super::ExceptionState,
        stage: Option<&dyn Fn() -> Result<(), E>>,
    ) -> Result<(), E> {
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)?;
        let mut retired = self.exc.replace(state);
        if stage.is_some() {
            // Genuine info/code roles keep their existing field-drop order.
            // Both retire even when the first reached callback withdrew the
            // caller's frame. No exception borrow spans either callback.
            drop(retired.info.take());
            drop(retired.native.info.take());
            let first = self.check_native_error_stage(stage);
            drop(retired.native.code.take());
            let after_code = self.check_native_error_stage(stage);
            drop(retired);
            let after = self.check_native_error_stage(stage);
            first?;
            after_code?;
            after?;
        } else {
            drop(retired);
        }
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)
    }

    // Compatibility port for actual callers which already check their Scope.
    pub(super) fn capture_native_error_objects(&self) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        let _ = self.capture_native_error_objects_checked(scope.currency());
    }

    /// Capture each byte-authored private role at its original reached stage.
    /// Code retirement finishes before reading and publishing the info role.
    pub(super) fn capture_native_error_objects_checked(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        self.capture_native_error_objects_using(currency, None)
    }

    pub(super) fn capture_native_error_objects_using<
        E: From<tcl_runtime_api::NativeExecutionError>,
    >(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        stage: Option<&dyn Fn() -> Result<(), E>>,
    ) -> Result<(), E> {
        self.check_native_error_stage(stage)?;
        currency.ensure_current_or_refuse().map_err(E::from)?;
        if self
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_none()
        {
            return Ok(());
        }
        let code = {
            let exc = self.exc.borrow();
            if exc.code.is_empty() && !exc.code_explicit {
                b"NONE".to_vec()
            } else {
                exc.code.clone()
            }
        };
        let original = self.native_default_error_code(&code);
        self.replace_native_error_object_using(
            currency,
            Variable::ErrorCode,
            Some(original),
            None,
            stage,
        )?;
        self.check_native_error_stage(stage)?;
        let info = self.exc.borrow().info.clone();
        let original = info
            .as_deref()
            .map(|bytes| obj::Owned::fresh(new_string(bytes)));
        self.replace_native_error_object_using(
            currency,
            Variable::ErrorInfo,
            original,
            Some(info.as_ref().map_or(0, Vec::len)),
            stage,
        )
    }

    /// Seed the byte accumulator and its selected original result role without
    /// borrowing exception state across the getter or displaced-owner retirement.
    pub(super) fn seed_error_info_checked(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        currency.ensure_current_or_refuse()?;
        self.check_native_error_object_readable(Variable::ErrorInfo)?;
        self.check_native_error_object_readable(Variable::ErrorCode)?;
        if self.exc.borrow().info.is_some() {
            return Ok(());
        }
        let has_variables = self
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_some();
        let original = obj::NativeObjectLifetime::retain(self.result.get());
        let reached = self.completion_result_bytes_checked();
        if has_variables && (reached.is_err() || currency.ensure_current_or_refuse().is_err()) {
            // C retains the result as `errorInfo` before it reads its string.
            self.exc.borrow_mut().native.info = Some(obj::Owned::retain(original.as_ptr()));
        }
        let bytes = reached?;
        currency.ensure_current_or_refuse()?;
        obj::check_native_liveness(original.as_ptr())
            .map_err(|error| self.refuse_completion_value_access(error))?;
        if self.result.get() != original.as_ptr() {
            return Err(self.refuse_completion_value_access(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "original error-info seed result replaced during getter",
                ),
            ));
        }
        if has_variables {
            self.replace_native_error_object_checked(
                currency,
                Variable::ErrorInfo,
                Some(obj::Owned::retain(original.as_ptr())),
                Some(bytes.len()),
            )?;
        }
        self.exc.borrow_mut().info = Some(bytes);
        drop(original);
        currency.ensure_current_or_refuse()
    }

    /// `Tcl_SetReturnOptions` with an error's `-errorinfo`: the trace starts
    /// at the result where none has, and, as `TclProcessReturn` sets
    /// `ERR_ALREADY_LOGGED`, the command reporting the error logs no frame.
    pub(crate) fn settle_error_info_as_logged(
        &mut self,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        let scope = super::native_operation_currency::NativeOperationScope::enter(self)?;
        self.seed_error_info_checked(scope.currency())?;
        self.update_native_error_info_checked(scope.currency())?;
        self.exc.borrow_mut().already_logged = true;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn update_native_error_info(&mut self) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        let _ = self.update_native_error_info_checked(scope.currency());
    }

    pub(crate) fn update_native_error_info_checked(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        currency.ensure_current_or_refuse()?;
        self.check_native_error_object_readable(Variable::ErrorInfo)?;
        self.check_native_error_object_readable(Variable::ErrorCode)?;
        if self.uses_c84_global_error_info() {
            return self.append_c84_global_error_info_checked(currency);
        }
        let dialect = self.native_invocation_dialect();
        if dialect.native_error_variable_protocol().is_none() {
            return Ok(());
        }
        let accumulated = self.exc.borrow().info.clone();
        let original_result = accumulated
            .is_none()
            .then(|| obj::NativeObjectLifetime::retain(self.result.get()));
        let reached = match accumulated {
            Some(bytes) => Ok(bytes),
            None => self.completion_result_bytes_checked(),
        };
        currency.ensure_current_or_refuse()?;
        if let Some(original) = &original_result {
            obj::check_native_liveness(original.as_ptr())
                .map_err(|error| self.refuse_completion_value_access(error))?;
            if self.result.get() != original.as_ptr() {
                return Err(self.refuse_completion_value_access(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "original error-info result replaced during getter",
                    ),
                ));
            }
        }
        let bytes = reached?;
        if self.exc.borrow().native.info.is_none() {
            self.retain_native_error_option_checked(currency, true, self.result.get())?;
        }
        let (original, length) = {
            let exc = self.exc.borrow();
            (
                obj::NativeObjectLifetime::retain(
                    exc.native
                        .info
                        .as_ref()
                        .expect("initialized private info")
                        .as_ptr(),
                ),
                exc.native.info_len,
            )
        };
        self.check_native_error_object(currency, Variable::ErrorInfo, &original)?;
        let suffix = bytes.get(length..).ok_or_else(|| {
            self.refuse_completion_value_access(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "native errorInfo append extent",
                ),
            )
        })?;
        if !suffix.is_empty() {
            let protocol = dialect.native_object_append_protocol(None).ok_or_else(|| {
                self.refuse_completion_value_access(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "native errorInfo append",
                    ),
                )
            })?;
            let objects = crate::value_ops::RuntimeAppendObjects {
                dialect,
                binary_recipe: dialect.byte_array_string_recipe(None),
            };
            let receiver = crate::value_ops::RuntimeAppendValue::borrowed(original.as_ptr());
            let mut check = || {
                self.check_native_error_object(currency, Variable::ErrorInfo, &original)
                    .map_err(|_| {
                        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                            "entered native errorInfo append",
                        )
                    })
            };
            let outcome = tcl_cmd_core::native_append::append_counted_bytes_checked(
                &objects,
                protocol.recipe(),
                &receiver,
                suffix,
                &mut check,
            );
            currency.ensure_current_or_refuse()?;
            self.check_native_error_object(currency, Variable::ErrorInfo, &original)?;
            let working = outcome.map_err(|error| self.refuse_completion_value_access(error))?;
            // This is the existing genuine working-to-private ownership transfer,
            // after its COW decision; the allocation lease adds no native +1.
            let published = obj::Owned::retain(working.as_ptr());
            drop(working);
            self.check_native_error_object(currency, Variable::ErrorInfo, &original)?;
            self.replace_native_error_object_checked(
                currency,
                Variable::ErrorInfo,
                Some(published),
                None,
            )?;
        }
        self.exc.borrow_mut().native.info_len = bytes.len();
        if self.exc.borrow().native.code.is_none() {
            self.replace_native_error_code_checked(currency, b"NONE")?;
        }
        self.exc.borrow_mut().native.legacy_copy = true;
        drop(original);
        currency.ensure_current_or_refuse()
    }

    fn append_c84_global_error_info_checked(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        #[cfg(test)]
        self.observe_c84_error_episode("c84.append_enter", None);
        currency.ensure_current_or_refuse()?;
        let Some(bytes) = self.exc.borrow().info.clone() else {
            return Ok(());
        };
        let original = obj::NativeObjectLifetime::retain(self.result.get());
        let reached = (|| {
            let starting = !self.exc.borrow().native.legacy_copy;
            let length = if starting {
                let length = self.completion_result_bytes_checked();
                self.check_c84_error_info_result(currency, &original)?;
                length?.len()
            } else {
                self.exc.borrow().native.info_len
            };
            let append =
                tcl_native_model::native_error_log::NativeErrorInfoAppend::from_accumulated(
                    &bytes, length,
                )
                .ok_or_else(|| {
                    self.refuse_completion_value_access(
                        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                            "native errorInfo append extent",
                        ),
                    )
                })?;
            if starting {
                #[cfg(test)]
                self.observe_c84_error_episode("c84.first_episode", None);
                // ERR_IN_PROGRESS is reached before the initial setter callback.
                {
                    let mut exc = self.exc.borrow_mut();
                    exc.native.info_len = length;
                    exc.native.legacy_copy = true;
                }
                #[cfg(not(test))]
                let _ = self.var_set(
                    Variable::ErrorInfo.global_name().as_bytes(),
                    original.as_ptr(),
                );
                #[cfg(test)]
                {
                    let stored = self.var_set(
                        Variable::ErrorInfo.global_name().as_bytes(),
                        original.as_ptr(),
                    );
                    self.observe_c84_error_episode("c84.store_error_info_ok", Some(stored.is_ok()));
                }
                // Rearm the reached flags before classifying callback cleanup.
                {
                    let mut exc = self.exc.borrow_mut();
                    exc.native.info_len = length;
                    exc.native.legacy_copy = true;
                }
                self.check_c84_error_info_result(currency, &original)?;
                if !self.exc.borrow().native.global_code_set {
                    let code = obj::Owned::fresh(new_string(b"NONE"));
                    #[cfg(not(test))]
                    let _ =
                        self.var_set(Variable::ErrorCode.global_name().as_bytes(), code.as_ptr());
                    #[cfg(test)]
                    {
                        let stored = self
                            .var_set(Variable::ErrorCode.global_name().as_bytes(), code.as_ptr());
                        self.observe_c84_error_episode(
                            "c84.store_error_code_ok",
                            Some(stored.is_ok()),
                        );
                    }
                    drop(code);
                    self.check_c84_error_info_result(currency, &original)?;
                }
            }
            let suffix = append.suffix();
            let logged = self.exc.borrow().already_logged;
            let appended = if suffix.is_empty() {
                Ok(super::VariableTraceGuestOutcome::Complete)
            } else {
                // The generated static global name selects the existing C
                // variable owner; the captured physical cell survives the worker.
                let name =
                    obj::Owned::fresh(new_string(Variable::ErrorInfo.global_name().as_bytes()));
                let selected = self.capture_original_c_variable_for(
                    name.as_ptr(),
                    tcl_syntax::native_variable_name::NativeVariableNameLookupPurpose::QuietWrite,
                );
                self.check_c84_error_info_result(currency, &original)?;
                let appended = match selected {
                    Ok(captured) => self
                        .append_native_counted_c_variable_bytes_checked(currency, captured, suffix),
                    Err(_) => Ok(super::VariableTraceGuestOutcome::GuestError),
                };
                drop(name);
                appended
            };
            // A reached append's flags settle before Host classification;
            // genuine Guest setter failure is ignored by Tcl_AddObjErrorInfo.
            {
                let mut exc = self.exc.borrow_mut();
                exc.native.info_len = append.accumulated_length();
                exc.info = Some(bytes);
                exc.native.legacy_copy = true;
                exc.already_logged = logged;
            }
            self.check_c84_error_info_result(currency, &original)?;
            let _ = appended?;
            // Tcl_AddObjErrorInfo ends at the counted setter. A subsequent
            // global getter belongs to its own caller, not this append purpose.
            currency.ensure_current_or_refuse()
        })();
        drop(original);
        currency.ensure_current_or_refuse()?;
        reached
    }

    fn check_c84_error_info_result(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        original: &obj::NativeObjectLifetime,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        currency.ensure_current_or_refuse()?;
        obj::check_native_liveness(original.as_ptr())
            .map_err(|error| self.refuse_completion_value_access(error))?;
        if self.result.get() != original.as_ptr() {
            return Err(self.refuse_completion_value_access(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "original C84 errorInfo result replaced during callback",
                ),
            ));
        }
        Ok(())
    }

    /// Publish the SAME private header at `Tcl_LogCommandInfo`'s reached
    /// compatibility setter without creating an additional object owner.
    pub(super) fn publish_traced_native_error_info(&mut self) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        let _ = self.publish_traced_native_error_info_checked(scope.currency());
    }

    fn publish_traced_native_error_info_checked(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        currency.ensure_current_or_refuse()?;
        let original = {
            let exc = self.exc.borrow();
            exc.native
                .info
                .as_ref()
                .map(|value| obj::NativeObjectLifetime::retain(value.as_ptr()))
        }
        .ok_or_else(|| {
            self.refuse_completion_value_access(
                tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "private errorInfo logging publication",
                ),
            )
        })?;
        self.check_native_error_object(currency, Variable::ErrorInfo, &original)?;
        // The current private field lends its actual pointer. The selected
        // variable setter and trace saved state own their independent roles.
        let _ = self.var_set(
            Variable::ErrorInfo.global_name().as_bytes(),
            original.as_ptr(),
        );
        self.check_native_error_object(currency, Variable::ErrorInfo, &original)?;
        drop(original);
        currency.ensure_current_or_refuse()
    }

    pub(crate) fn native_private_error_object_checked(
        &self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
        info: bool,
    ) -> Result<Option<obj::Owned>, tcl_runtime_api::NativeExecutionError> {
        let variable = if info {
            Variable::ErrorInfo
        } else {
            Variable::ErrorCode
        };
        currency.ensure_current_or_refuse()?;
        self.check_native_error_object_readable(variable)?;
        if self
            .native_invocation_dialect()
            .native_error_variable_protocol()
            .is_none()
        {
            return Ok(None);
        }
        let pointer = {
            let exc = self.exc.borrow();
            if info {
                &exc.native.info
            } else {
                &exc.native.code
            }
            .as_ref()
            .map(obj::Owned::as_ptr)
        };
        let Some(pointer) = pointer else {
            return Ok(None);
        };
        obj::check_native_liveness(pointer)
            .map_err(|error| self.clone().refuse_completion_value_access(error))?;
        let original = obj::NativeObjectLifetime::retain(pointer);
        self.check_native_error_object(currency, variable, &original)?;
        let held = obj::Owned::retain(pointer);
        drop(original);
        currency.ensure_current_or_refuse()?;
        Ok(Some(held))
    }

    #[cfg(test)]
    pub(crate) fn native_private_error_object(&self, info: bool) -> Option<obj::Owned> {
        self.check_native_error_object_readable(if info {
            Variable::ErrorInfo
        } else {
            Variable::ErrorCode
        })
        .ok()?;
        self.native_invocation_dialect()
            .native_error_variable_protocol()?;
        let exc = self.exc.borrow();
        if info {
            exc.native.info.clone()
        } else {
            exc.native.code.clone()
        }
    }

    pub(super) fn reset_native_error_objects_before_trace_script(&mut self) {
        if self.exc.borrow().native.legacy_copy {
            self.publish_native_error_objects();
        }
    }

    pub(super) fn publish_native_error_objects(&mut self) {
        let Ok(scope) = super::native_operation_currency::NativeOperationScope::enter(self) else {
            return;
        };
        let _ = self.publish_native_error_objects_checked(scope.currency());
    }

    pub(super) fn publish_native_error_objects_checked(
        &mut self,
        currency: &super::native_operation_currency::NativeOperationCurrency,
    ) -> Result<(), tcl_runtime_api::NativeExecutionError> {
        currency.ensure_current_or_refuse()?;
        let Some(protocol) = self
            .native_invocation_dialect()
            .native_error_variable_protocol()
        else {
            return Ok(());
        };
        for &variable in protocol.reset_order() {
            let original = {
                let exc = self.exc.borrow();
                if !exc.native.legacy_copy {
                    None
                } else {
                    match variable {
                        Variable::ErrorInfo => &exc.native.info,
                        Variable::ErrorCode => &exc.native.code,
                    }
                    .as_ref()
                    .map(|value| obj::NativeObjectLifetime::retain(value.as_ptr()))
                }
            };
            if let Some(original) = &original {
                self.check_native_error_object(currency, variable, original)?;
                // Preserve the genuine borrowed private role throughout this
                // reached setter. This allocation lease adds no native +1.
                let _ = self.var_set(variable.global_name().as_bytes(), original.as_ptr());
            }
            // The reached setter's field cleanup is mandatory, including when
            // its callback retained a first cause. The shared descriptor keeps
            // the old raw role until the actual native decrement completes.
            let reached = self.retire_native_error_object_checked(
                currency,
                variable,
                NativeErrorObjectRetirementPurpose::SelectedReset,
            );
            drop(original);
            currency.ensure_current_or_refuse()?;
            reached?;
        }
        self.exc.borrow_mut().native.legacy_copy = false;
        self.clear_return_options_checked()?;
        currency.ensure_current_or_refuse()
    }
}

#[cfg(test)]
mod tests;
