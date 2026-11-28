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

//! The VM's internal error type.

use tcl_runtime_api::{Code, Completion, NativeExecutionError};
use tcl_syntax::raw_string::{NativeValueAccessRefusal, RawString, UnicodeAccessError};

use crate::value::Value;

/// An operational failure that guest Tcl completion cannot represent.
#[derive(Debug, Clone)]
pub enum TclHostFailure {
    /// A concrete value operation is unavailable to this backend.
    ValueAccess(NativeValueAccessRefusal),
    /// A compilation or reached execution provider obligation.
    Execution(NativeExecutionError),
    /// A context-free value API has no interpreter state for an Unchanged
    /// primitive error-code obligation. VM-aware getters resolve this directly.
    PrimitiveErrorStateRequired(Box<tcl_syntax::scalar_getter::NativeScalarGetterError>),
}

fn resident_projection_failure(error: &tcl_syntax::value::ValueError) -> TclHostFailure {
    TclHostFailure::ValueAccess(error.native_access_refusal().unwrap_or(
        NativeValueAccessRefusal::CommandProtocolUnavailable("borrowed guest value projection"),
    ))
}

impl std::fmt::Display for TclHostFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ValueAccess(error) => error.fmt(formatter),
            Self::Execution(error) => error.fmt(formatter),
            Self::PrimitiveErrorStateRequired(_) => formatter
                .write_str("primitive getter error requires retained interpreter error-code state"),
        }
    }
}

/// Internal evaluation failure preserves either the complete original guest
/// completion or an operational host refusal. Guest results and options retain
/// their actual objects until an explicit consumer requests a byte/text view.
#[derive(Debug, Clone)]
pub enum TclError {
    /// A guest completion propagated through an internal evaluation helper.
    Guest(Completion<Value>),
    /// A host refusal, outside guest catch/try and completion settlement.
    Host(TclHostFailure),
}

impl TclError {
    /// Build an ordinary guest error with its explicit default error code.
    pub fn new(message: impl AsRef<[u8]>) -> Self {
        Self::Guest(crate::command::err_with_code(message, b"NONE"))
    }

    /// Build a fresh control completion. Propagating an existing completion
    /// must instead use [`Self::from_completion`] to retain all its options.
    pub fn with_code(message: impl AsRef<[u8]>, code: Code) -> Self {
        let (option_code, level) = if code == Code::Return {
            (Code::Ok, 1)
        } else {
            (code, 0)
        };
        Self::Guest(Completion::new(
            code,
            Value::from_string_bytes(message.as_ref()),
            crate::command::options_dict(option_code, level, &[]),
        ))
    }

    /// Build an ordinary guest error with an authored structured error code.
    pub fn with_error_code(message: impl AsRef<[u8]>, error_code: impl AsRef<[u8]>) -> Self {
        Self::Guest(crate::command::err_with_code(message, error_code))
    }

    /// Retain an existing completion without rendering or rebuilding objects.
    #[must_use]
    pub const fn from_completion(completion: Completion<Value>) -> Self {
        Self::Guest(completion)
    }

    /// Retain the complete operational execution failure.
    #[must_use]
    pub const fn from_execution_failure(error: NativeExecutionError) -> Self {
        Self::Host(TclHostFailure::Execution(error))
    }

    /// The retained guest completion, independently of its control code.
    #[must_use]
    pub const fn guest_completion(&self) -> Option<&Completion<Value>> {
        match self {
            Self::Guest(completion) => Some(completion),
            Self::Host(_) => None,
        }
    }

    /// Whether this failure belongs to the operational host channel.
    #[must_use]
    pub const fn is_host(&self) -> bool {
        matches!(self, Self::Host(_))
    }

    /// Whether the original guest completion is an ordinary Tcl error.
    #[must_use]
    pub fn is_guest_error(&self) -> bool {
        self.guest_completion()
            .is_some_and(|completion| completion.code == Code::Error)
    }

    /// Compatibility projection of a concrete value-access refusal.
    #[must_use]
    pub const fn native_access_refusal(&self) -> Option<NativeValueAccessRefusal> {
        match self {
            Self::Host(TclHostFailure::ValueAccess(refusal)) => Some(*refusal),
            _ => None,
        }
    }

    /// Borrow already resident guest bytes without conversion or materialisation.
    ///
    /// # Errors
    /// Host failures retain their channel; nonresident values require
    /// `message_bytes_in` with the actual interpreter getter owner.
    pub fn message_bytes(&self) -> Result<std::rc::Rc<[u8]>, TclHostFailure> {
        match self {
            Self::Guest(completion) => {
                completion
                    .result
                    .check_native_header()
                    .map_err(|error| resident_projection_failure(&error))?;
                completion.result.resident_string_bytes().ok_or_else(|| {
                    resident_projection_failure(
                        &tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                            "borrowed guest message",
                        ),
                    )
                })
            }
            Self::Host(error) => Err(error.clone()),
        }
    }

    /// Project a guest message as Unicode only where the consumer requires it.
    ///
    /// # Errors
    /// Preserves host failures and refuses non-Unicode guest message bytes.
    pub fn message_unicode(&self) -> Result<std::rc::Rc<str>, TclHostFailure> {
        RawString::from_bytes(self.message_bytes()?.as_ref())
            .unicode()
            .map_err(|error| TclHostFailure::ValueAccess(error.into()))
    }

    /// Read actual guest message bytes at the current interpreter getter owner.
    pub fn message_bytes_in(&self, vm: &mut crate::Vm) -> Result<std::rc::Rc<[u8]>, TclError> {
        if let Some(cause) = vm.execution_refusal.clone() {
            return Err(TclError::from_execution_failure(cause));
        }
        match self {
            Self::Host(cause) => Err(cause.clone().into()),
            Self::Guest(completion) => {
                let bytes =
                    tcl_syntax::value::ValueOps::native_string_bytes(vm, &completion.result)
                        .map_err(|error| crate::command::completion_option_failure(vm, error))?;
                completion
                    .result
                    .check_native_header()
                    .map_err(|error| crate::command::completion_option_failure(vm, error))?;
                if let Some(cause) = vm.execution_refusal.clone() {
                    return Err(TclError::from_execution_failure(cause));
                }
                Ok(bytes)
            }
        }
    }

    /// Read a retained completion at the actual getter, then require host Unicode.
    ///
    /// # Errors
    /// Preserves the first Host cause and original bytes when Unicode is unavailable.
    pub fn message_unicode_in(&self, vm: &mut crate::Vm) -> Result<std::rc::Rc<str>, TclError> {
        RawString::from_bytes(self.message_bytes_in(vm)?.as_ref())
            .unicode()
            .map_err(|error| crate::command::completion_option_failure(vm, error))
    }

    /// Resident authored error-code bytes; unavailable backing is a failure,
    /// independent of genuinely absent metadata. No native getter is inferred.
    pub fn error_code_bytes(&self) -> Result<Option<std::rc::Rc<[u8]>>, TclHostFailure> {
        match self {
            Self::Host(cause) => Err(cause.clone()),
            Self::Guest(completion) if completion.code == Code::Error => {
                let original =
                    crate::command::opt_get_resident_checked(&completion.options, b"-errorcode")
                        .map_err(|error| resident_projection_failure(&error))?;
                original
                    .map(|value| {
                        value
                            .check_native_header()
                            .map_err(|error| resident_projection_failure(&error))?;
                        value.resident_string_bytes().ok_or_else(|| {
                            resident_projection_failure(
                                &tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                                    "borrowed error-code bytes",
                                ),
                            )
                        })
                    })
                    .transpose()
            }
            Self::Guest(_) => Ok(None),
        }
    }

    /// Read exact error-code bytes through the actual retained option/getter owner.
    pub fn error_code_bytes_in(
        &self,
        vm: &mut crate::Vm,
    ) -> Result<Option<std::rc::Rc<[u8]>>, TclError> {
        if let Some(cause) = vm.execution_refusal.clone() {
            return Err(TclError::from_execution_failure(cause));
        }
        match self {
            Self::Host(cause) => Err(cause.clone().into()),
            Self::Guest(completion) if completion.code == Code::Error => {
                crate::command::opt_get_checked(vm, &completion.options, b"-errorcode")?
                    .map(|value| {
                        tcl_syntax::value::ValueOps::native_string_bytes(vm, &value)
                            .map_err(|error| crate::command::completion_option_failure(vm, error))
                    })
                    .transpose()
            }
            Self::Guest(_) => Ok(None),
        }
    }

    /// Replace authored resident-list error metadata. Original native option
    /// conversion/mutation requires the interpreter-aware checked owner.
    pub(crate) fn set_error_code(&mut self, code: impl AsRef<[u8]>) -> Result<(), TclHostFailure> {
        let completion = match self {
            Self::Guest(completion) => completion,
            Self::Host(cause) => return Err(cause.clone()),
        };
        if completion.code != Code::Error {
            return Ok(());
        }
        if completion
            .options
            .with_cached_dictionary_representation(|_, _| ())
            .is_some()
        {
            return Err(resident_projection_failure(
                &tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                    "borrowed Dictionary error-code mutation",
                ),
            ));
        }
        let pairs = crate::command::completion_option_rows_resident(&completion.options)
            .map_err(|error| resident_projection_failure(&error))?;
        let mut replacement = Vec::with_capacity(pairs.len() * 2 + 2);
        let mut replaced = false;
        for (key, value) in pairs {
            key.check_native_header()
                .map_err(|error| resident_projection_failure(&error))?;
            let bytes = key.resident_string_bytes().ok_or_else(|| {
                resident_projection_failure(
                    &tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "borrowed option key",
                    ),
                )
            })?;
            let matched = bytes.as_ref() == b"-errorcode";
            replacement.push(key);
            replacement.push(if matched {
                replaced = true;
                Value::from_string_bytes(code.as_ref())
            } else {
                value
            });
        }
        if !replaced {
            replacement.extend([
                Value::string("-errorcode"),
                Value::from_string_bytes(code.as_ref()),
            ]);
        }
        completion.options = Value::list(replacement);
        Ok(())
    }

    /// Move the original completion into a guest dispatch boundary.
    ///
    /// # Errors
    /// Operational host failures remain outside guest Tcl completion.
    pub fn into_completion(self) -> Result<Completion<Value>, TclHostFailure> {
        match self {
            Self::Guest(completion) => Ok(completion),
            Self::Host(error) => Err(error),
        }
    }

    /// Move the original guest result object into a value consumer.
    ///
    /// # Errors
    /// Operational host failures cannot become guest values.
    pub fn into_value(self) -> Result<Value, TclHostFailure> {
        self.into_completion().map(|completion| completion.result)
    }
}

impl From<TclHostFailure> for TclError {
    fn from(error: TclHostFailure) -> Self {
        Self::Host(error)
    }
}

impl From<NativeValueAccessRefusal> for TclError {
    fn from(refusal: NativeValueAccessRefusal) -> Self {
        Self::Host(TclHostFailure::ValueAccess(refusal))
    }
}

impl From<UnicodeAccessError> for TclError {
    fn from(refusal: UnicodeAccessError) -> Self {
        NativeValueAccessRefusal::from(refusal).into()
    }
}

impl From<tcl_syntax::value::ValueError> for TclError {
    fn from(error: tcl_syntax::value::ValueError) -> Self {
        if let Some(refusal) = error.native_access_refusal() {
            return refusal.into();
        }
        let details = tcl_cmd_core::CmdError::from(error).into_byte_details();
        let code = match details.error_code {
            tcl_cmd_core::CmdErrorCodeUpdate::WrongArguments => {
                return tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable("wrong arguments").into();
            }
            tcl_cmd_core::CmdErrorCodeUpdate::Default => Value::string("NONE"),
            tcl_cmd_core::CmdErrorCodeUpdate::Set(bytes) => Value::from_string_bytes(bytes),
            tcl_cmd_core::CmdErrorCodeUpdate::Unchanged => {
                return Self::Host(TclHostFailure::PrimitiveErrorStateRequired(
                    details
                        .primitive_getter
                        .expect("Unchanged originates in retained primitive getter"),
                ));
            }
        };
        let message = details
            .primitive_getter
            .as_ref()
            .map_or(details.message.as_slice(), |getter| {
                getter.eval_result_bytes(&details.message)
            });
        let mut extra = vec![("-errorcode", code)];
        if let Some(info) = details.error_info {
            extra.push(("-errorinfo", Value::from_string_bytes(info)));
        }
        if let Some(line) = details.error_line {
            extra.push(("-errorline", Value::int(line)));
        }
        Self::Guest(Completion::new_error_metadata(
            Code::Error,
            Value::from_string_bytes(message),
            crate::command::options_dict(Code::Error, 0, &extra),
        ))
    }
}
