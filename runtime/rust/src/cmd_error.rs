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

//! Tcl exception commands, original return-options dictionaries and error state.
//!
//! `catch` and `try` snapshot original results and private metadata before
//! resetting interpreter state. The shared completion-options owner supplies
//! native key ordering; physical snapshots duplicate the private dictionary.
//!
//! See `list.rs` for the module-level `not_unsafe_ptr_arg_deref` rationale.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::dict;
use crate::frame::VarError;
use crate::interp::{drop_fresh, new_string, obj_bytes, Code, Interp};
use crate::obj::{self, TclObj};
use tcl_registry::special_vars::ErrorVariableDialect;
use tcl_registry::JimTryDialect;
use tcl_runtime_api::completion_options::{self, ErrorOptions, OptionValue};

/// Register `catch`, `error`, `try`, and `throw`.
pub fn install(interp: &mut Interp) {
    install_for_bootstrap(interp, None);
}

pub(crate) fn install_for_bootstrap(
    interp: &mut Interp,
    native: Option<tcl_registry::special_vars::NativeBootstrapProtocol>,
) {
    interp.register_stock_builtin(b"catch", catch_cmd);
    interp.register_stock_builtin(b"error", error_cmd);
    if native.is_none_or(|protocol| protocol.registers_core_try()) {
        interp.register_stock_builtin(b"try", try_cmd);
    }
    if native.is_none_or(|protocol| protocol.registers_core_throw()) {
        interp.register_stock_builtin(b"throw", throw_cmd);
    }
}

// catch

/// `catch script ?resultVarName? ?optionsVarName?` — evaluate `script`, trap any
/// completion code, and return it as an integer (0=ok … 4=continue).
pub(crate) fn catch_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    #[cfg(test)]
    interp.observe_c84_error_episode("catch.enter", None);
    let dialect = interp.native_invocation_dialect();
    let jim = dialect.family() == Some(tcl_dialect::model::Family::Jim);
    if dialect.return_options_protocol()
        == Some(tcl_cmd_core::return_options::ReturnOptionsProtocol::Jim084)
    {
        if let Err(error) = interp.reset_original_jim_catch_error_code() {
            if interp.host_refusal_pending() {
                return Code::Error;
            }
            let _ = error;
        }
    }
    let jim_original = if jim {
        match crate::interp::native_arguments::OriginalArguments::enter(interp, &argv[1..]) {
            Ok(original) => Some(original),
            Err(error) => return interp.report_cmd_error(error),
        }
    } else {
        None
    };
    let selected = if let Some(original) = &jim_original {
        let selected = tcl_registry::catch_invocation::select_native_jim_catch_invocation(
            argv.len() - 1,
            dialect,
            |index| {
                original.check_original_for(interp, index, argv[index + 1])?;
                let reached = original.bytes(index)?;
                original.check_original_for(interp, index, argv[index + 1])?;
                Ok::<_, tcl_cmd_core::CmdError>(reached.to_vec())
            },
        );
        if let Err(error) = original.check_for(interp) {
            return interp.report_cmd_error(error);
        }
        match selected {
            Ok(selected) => selected,
            Err(error) => return interp.report_cmd_error(error),
        }
    } else {
        tcl_registry::catch_invocation::select_original_catch_invocation(
            argv.len() - 1,
            dialect,
            |index| Ok::<_, std::convert::Infallible>(obj_bytes(argv[index + 1])),
        )
        .unwrap_or_else(|error| match error {})
    };
    let tcl_registry::catch_invocation::CatchInvocationSelection::Valid(selected) = selected else {
        let synopsis: &[u8] = if dialect.family() == Some(tcl_dialect::model::Family::Jim) {
            b"catch ?-?no?code ... --? script ?resultVarName? ?optionVarName?".as_slice()
        } else if dialect.completion_options_policy()
            == Some(tcl_native_model::CompletionOptionsPolicy::Legacy)
        {
            b"catch command ?varName?"
        } else {
            b"catch script ?resultVarName? ?optionVarName?"
        };
        #[cfg(test)]
        interp.observe_c84_error_episode("catch.invalid_arity", None);
        return interp.wrong_args(synopsis);
    };
    // The caught body is a fresh completion scope. Commands within it retain
    // carried options until a later command replaces them, but neither the
    // caller's prior options nor the caught body's options belong to the
    // successful `catch` command itself.
    if let Err(first) = interp.clear_return_options_checked() {
        return interp.refuse_native_execution(first);
    }
    // `catch` is bytecode-compiled inline (C's `TclCompileCatchCmd`): a literal
    // body runs in the **same** `info frame` level and the same `codePtr->source`
    // as the enclosing proc/script. `eval_control_body` reproduces that — sharing
    // the enclosing frame in a proc (so `info frame` depth and the body-relative
    // `errorLine` for `MakeProcError` stay correct), while a top-level or dynamic
    // body still evaluates as its own frame.
    // A `catch` the release compiles with its substituted script word
    // evaluates that word's value (`INST_EVAL_STK`) as a script of its own.
    let literal_if_compiled = if jim_original.is_none() {
        catch_compiled_body(interp, argv)
    } else {
        None
    };
    let evaluates_script_word = literal_if_compiled == Some(false);
    if evaluates_script_word {
        crate::list::read_as_other_type(argv[selected.script_at + 1]);
    }
    if let Some(original) = &jim_original {
        if let Err(error) =
            original.check_original_for(interp, selected.script_at, argv[selected.script_at + 1])
        {
            return interp.report_cmd_error(error);
        }
    }
    let (mut code, skip_handler) =
        interp.eval_exception_body(argv[selected.script_at + 1], literal_if_compiled);
    #[cfg(test)]
    interp.observe_c84_error_episode("catch.body_return_error", Some(code == Code::Error));
    if let Some(original) = &jim_original {
        if let Err(error) = original.check_for(interp) {
            return interp.report_cmd_error(error);
        }
    }
    if interp.host_refusal_pending() {
        return Code::Error;
    }
    // The compiled `catch` evaluates the script word's value, and an error
    // leaving it logs the `catch` before the range catches it.
    if code == Code::Error && evaluates_script_word {
        interp.clear_error_logged();
        interp.log_current_command();
    }
    let jim_error_code = if jim {
        interp.reset_jim_error_capture();
        match interp.capture_original_jim_error_code() {
            Ok(captured) => Some(captured),
            Err(error) => return interp.report_cmd_error(error),
        }
    } else {
        None
    };
    if skip_handler {
        return code;
    }
    // An `exit` in the body is uncatchable (C's `Tcl_Exit`): re-propagate it
    // instead of turning it into a caught return code.
    if interp.exit_pending() {
        if dialect.family() != Some(tcl_dialect::model::Family::Jim) || selected.ignores(6) {
            return code;
        }
        let status = interp.take_exit().expect("pending process exit");
        interp.set_result_bytes(status.to_string().as_bytes());
        code = Code::from_int(6);
    }
    if selected.ignores(code.as_int()) {
        return jim_original
            .as_ref()
            .map_or(code, |original| original.finish(code));
    }
    // C captures before output construction; Jim reads after the name's Length.
    let result = (!jim).then(|| crate::obj::Owned::retain(interp.get_obj_result()));
    let options = if !jim && selected.options_var_at.is_some() {
        match completion_options(interp, code) {
            Ok(options) => Some(crate::obj::Owned::fresh(options)),
            Err(error) => return interp.refuse_native_execution(error),
        }
    } else {
        None
    };
    if !jim {
        if let Err(first) = interp.clear_return_options_checked() {
            return interp.refuse_native_execution(first);
        }
    }
    let selection = interp.active_native_compilation_selection();
    let Some(order) = selected.output_order(dialect, selection).indices(selected) else {
        return interp.error(b"native catch output protocol is not selected");
    };
    let original_c_names = interp.native_c_variable_name_protocol().is_some();
    for index in order.into_iter().flatten() {
        let original = if jim || original_c_names {
            match crate::interp::native_arguments::OriginalArguments::enter(
                interp,
                &[argv[index + 1]],
            ) {
                Ok(original) => Some(original),
                Err(error) => return interp.report_cmd_error(error),
            }
        } else {
            None
        };
        let name = match &original {
            Some(original) if jim => match original.bytes(0) {
                Ok(bytes) => Some(bytes.to_vec()),
                Err(error) => return interp.report_cmd_error(error),
            },
            Some(_) => None,
            None => Some(obj_bytes(argv[index + 1])),
        };
        if jim && name.as_ref().is_some_and(Vec::is_empty) {
            continue;
        }
        let jim_options = if jim && Some(index) == selected.options_var_at {
            match jim_options_object_with_captured_error_code(
                interp,
                jim_error_code
                    .as_ref()
                    .expect("Jim getter reached after body"),
                code,
            ) {
                Ok(options) => Some(options),
                Err(error) => return interp.refuse_native_execution(error),
            }
        } else {
            None
        };
        let value = if Some(index) == selected.options_var_at {
            jim_options
                .as_ref()
                .or(options.as_ref())
                .expect("options requested above")
                .as_ptr()
        } else {
            result
                .as_ref()
                .map_or_else(|| interp.get_obj_result(), obj::Owned::as_ptr)
        };
        if let Some(original) = &original {
            if let Err(error) = original.check_original_for(interp, 0, argv[index + 1]) {
                return interp.report_cmd_error(error);
            }
            let caught = interp.unwinding_error_info();
            let assigned = interp.assign_original_named_variable(argv[index + 1], value);
            if let Err(error) = original.check_original_for(interp, 0, argv[index + 1]) {
                return interp.report_cmd_error(error);
            }
            if let Err(code) = assigned {
                if interp.host_refusal_pending() {
                    return code;
                }
                if !jim {
                    if interp.runtime_version() >= tcl_dialect::TclVersion::V8_6 {
                        // The failed store unwinds with the body's errorInfo.
                        interp.continue_error_info(caught);
                        return code;
                    }
                    // Before 8.6 `catch` words its own failed store.
                    interp.forget_error();
                    return interp.set_error(if Some(index) == selected.options_var_at {
                        b"couldn't save return options in variable"
                    } else {
                        b"couldn't save command result in variable"
                    });
                }
                break;
            }
        } else {
            let name = name.as_deref().expect("byte-name output fallback");
            if let Err(error) = set_var_or_elem(interp, name, value) {
                return crate::builtins::var_error(interp, name, error);
            }
        }
    }
    if jim {
        if let Err(first) = interp.clear_return_options_checked() {
            return interp.refuse_native_execution(first);
        }
    }
    // The error is now caught: publish the accumulated trace to the
    // `::errorInfo`/`::errorCode` globals (so a later `set ::errorInfo` reads it)
    // and reset the accumulator for the next error.
    if code == Code::Error {
        #[cfg(test)]
        interp.observe_c84_error_episode("catch.before_publish", None);
        interp.publish_and_reset_error();
        #[cfg(test)]
        interp.observe_c84_error_episode("catch.after_publish", None);
        if interp.host_refusal_pending() {
            return Code::Error;
        }
    }
    interp.set_result_bytes(code.as_int().to_string().as_bytes());
    jim_original
        .as_ref()
        .map_or(Code::Ok, |original| original.finish(Code::Ok))
}

/// Whether the script of a `catch` the release compiles is literal, and `None`
/// where it runs the command. `TclCompileCatchCmd` evaluates a substituted
/// script through `INST_EVAL_STK`, which compiles the value whatever it holds.
/// Each variable needs a compiled local: a procedure body
/// makes one of a plain name, and any other script finds only those of the
/// procedure frame it runs in (`TclFindCompiledLocal`).
fn catch_compiled_body(interp: &Interp, argv: &[*mut TclObj]) -> Option<bool> {
    let literal = interp.compiled_exception_words(argv)?;
    let vars: Vec<Vec<u8>> = argv[2..].iter().map(|&var| obj_bytes(var)).collect();
    (vars
        .iter()
        .zip(&literal[2..])
        .all(|(name, &literal)| literal && is_local_scalar_name(name))
        && (vars.is_empty() || interp.compiles_locals() || interp.frame_compiled_locals(&vars)))
    .then_some(literal[1])
}

/// Whether a compile procedure can make `name` a local scalar
/// (`LocalScalarFromToken`): neither qualified nor an array element.
fn is_local_scalar_name(name: &[u8]) -> bool {
    !tcl_syntax::naming::is_qualified(name) && crate::frame::split_array_ref(name).1.is_none()
}

/// Write `obj` to `name`, routing `arr(a)` to the array *element* rather than
/// a literal scalar named `arr(a)` — the same
/// `split_array_ref`/`var_set`/`var_set_elem` routing `set` uses, so
/// `catch`'s result/options vars and `try`'s handler vars don't hand-roll a
/// second name parser.
pub(crate) fn set_var_or_elem(
    interp: &mut Interp,
    name: &[u8],
    obj: *mut TclObj,
) -> Result<(), VarError> {
    let (base, elem) = crate::frame::split_array_ref(name);
    match &elem {
        Some(k) => interp.var_set_elem(&base, k, obj),
        None => interp.var_set(&base, obj),
    }
}

/// Publish options from the one earlier getter at the actual raw-exit stage.
pub(crate) fn jim_options_object_with_captured_error_code(
    interp: &mut Interp,
    captured: &crate::interp::OriginalJimErrorCodeCapture,
    code: Code,
) -> Result<obj::Owned, tcl_runtime_api::NativeExecutionError> {
    let pairs = interp.jim_option_pairs_with_captured_error_code(captured, code)?;
    let result = jim_options_pairs_raw(interp, pairs)?;
    let original = obj::NativeObjectLifetime::retain(result);
    if let Err(error) = captured.check_context(interp) {
        if let Ok(result) = original.checked_ptr() {
            drop_fresh(result);
        }
        return Err(error
            .native_execution_refusal()
            .cloned()
            .unwrap_or_else(|| {
                interp.refuse_completion_value_access(
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "original Jim options publication context",
                    ),
                )
            }));
    }
    let result = original
        .checked_ptr()
        .map_err(|error| interp.refuse_completion_value_access(error))?;
    Ok(obj::Owned::fresh(result))
}

fn jim_options_raw(
    interp: &mut Interp,
    receipt: tcl_runtime_api::jim_return_state::JimReturnReceipt<obj::Owned>,
    code: Code,
) -> Result<*mut TclObj, tcl_runtime_api::NativeExecutionError> {
    jim_options_pairs_raw(interp, receipt.option_pairs(code))
}

fn jim_options_pairs_raw(
    interp: &mut Interp,
    pairs: Vec<(&'static [u8], OptionValue<obj::Owned>)>,
) -> Result<*mut TclObj, tcl_runtime_api::NativeExecutionError> {
    if let Some(error) = interp.native_execution_refusal() {
        return Err(error);
    }
    let values: Vec<_> = pairs
        .into_iter()
        .flat_map(|(key, value)| {
            [
                obj::Owned::fresh(new_string(key)),
                match value {
                    OptionValue::Integer(integer) => {
                        obj::Owned::fresh(obj::new_wide_int_obj(integer))
                    }
                    OptionValue::Value(original) => original,
                },
            ]
        })
        .collect();
    let pointers: Vec<_> = values.iter().map(obj::Owned::as_ptr).collect();
    finish_completion_options(interp, interp.new_list_object(&pointers))
}

fn finish_completion_options(
    interp: &Interp,
    options: *mut TclObj,
) -> Result<*mut TclObj, tcl_runtime_api::NativeExecutionError> {
    if let Some(error) = interp.native_execution_refusal() {
        drop_fresh(options);
        Err(error)
    } else {
        Ok(options)
    }
}

/// Retain exact options or return the first host cause before any guest store.
/// A returned pointer is fresh; a refusal returns no object or placeholder dict.
pub(crate) fn completion_options(
    interp: &mut Interp,
    code: Code,
) -> Result<*mut TclObj, tcl_runtime_api::NativeExecutionError> {
    let scope = crate::interp::native_operation_currency::NativeOperationScope::enter(interp)?;
    let reached = (|| -> Result<*mut TclObj, tcl_runtime_api::NativeExecutionError> {
        if let Some(error) = interp.native_execution_refusal() {
            return Err(error);
        }
        if interp.uses_jim_error_stack() {
            let receipt = interp.jim_return_receipt()?;
            return jim_options_raw(interp, receipt, code);
        }
        // Tcl_GetReturnOptions reaches Tcl_AddObjErrorInfo with an empty suffix
        // on an ERROR result. In particular, this re-arms legacy publication
        // after a compatibility write trace evaluated and reset the interpreter.
        // Keep the restored private original; no bytes are appended here. C8.4
        // has no Tcl_GetReturnOptions and retains its global error-info path.
        if code == Code::Error
            && interp
                .native_invocation_dialect()
                .native_error_variable_protocol()
                .is_some()
        {
            interp.update_native_error_info_checked(scope.currency())?;
        }
        // A body that completed via `return` propagates the return's *own* requested
        // options (`-code C -level L`), not the settled `RETURN`(2)/level-0 — what
        // `catch`'s options dict and TIP 329 `-during` chaining record
        // (`Tcl_GetReturnOptions`, `tclResult.c`). Every other code is at level 0.
        let (eff_code, level) = if code == Code::Return {
            (interp.pending_return_code(), interp.pending_return_level())
        } else {
            (code, 0)
        };
        let carried = interp.pending_return_option_objects_checked(scope.currency())?;
        let protocol = interp.native_invocation_dialect().return_options_protocol();
        let error = if eff_code == Code::Error {
            Some(ErrorOptions {
                error_code: Some(
                    if let Some(pair) = carried.iter().find(|pair| {
                        protocol.is_some_and(|protocol| pair.name_in(protocol) == b"-errorcode")
                    }) {
                        pair.value.clone()
                    } else if let Some(original) =
                        interp.native_private_error_object_checked(scope.currency(), false)?
                    {
                        original
                    } else {
                        let bytes = interp.error_code_bytes_checked()?;
                        crate::obj::Owned::fresh(new_string(&bytes))
                    },
                ),
                error_info: if level == 0 {
                    Some(
                        if let Some(original) =
                            interp.native_private_error_object_checked(scope.currency(), true)?
                        {
                            original
                        } else {
                            let bytes = interp.completion_error_info_bytes_checked()?;
                            crate::obj::Owned::fresh(new_string(&bytes))
                        },
                    )
                } else {
                    None
                },
                error_stack: if level == 0
                    && !interp.uses_jim_error_stack()
                    && interp.runtime_version().has_error_stack()
                {
                    Some(interp.original_error_stack_value_checked(scope.currency())?)
                } else {
                    None
                },
                // The line goes with the trace, also one a `return` sets.
                error_line: ((level == 0
                    || carried.iter().any(|pair| {
                        protocol.is_some_and(|protocol| pair.name_in(protocol) == b"-errorinfo")
                    }))
                    && !interp.uses_jim_error_stack())
                .then(|| i64::from(interp.error_line())),
                during: (level == 0)
                    .then(|| interp.during_opts().map(crate::obj::Owned::retain))
                    .flatten(),
            })
        } else {
            None
        };
        let values: Vec<_> = carried
            .iter()
            .map(|pair| (pair.key_bytes.clone(), pair.value.clone()))
            .collect();
        let planned = completion_options::plan(
            interp.runtime_version(),
            eff_code,
            i64::try_from(level).unwrap_or(i64::MAX),
            &values,
            error.as_ref(),
        );
        if let Some((original, strings)) =
            interp.duplicate_original_return_options(scope.currency())?
        {
            let snapshot = crate::dict::PreparedNativeDictionary::prepare_using(
                Some(original.as_ptr()),
                strings,
                &|| scope.currency().ensure_current_or_refuse(),
                &|error| interp.clone().refuse_completion_value_access(error),
            )?;
            drop(original);
            scope.currency().ensure_current_or_refuse()?;
            let original_currency = scope.currency().clone();
            let stage: crate::dict::NativeDictionaryStageCheck = std::rc::Rc::new(move || {
                original_currency.ensure_current_or_refuse().map_err(|_| {
                    tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                        "original completion options stage",
                    )
                })
            });
            let mut working = crate::dict::EnteredNativeDictionary::borrowed_prepared(
                snapshot.original(),
                strings,
                scope.currency(),
                stage,
            )
            .map_err(|error| interp.refuse_completion_value_access(error))?;
            let overlay = completion_options::plan_with_origin(
                interp.runtime_version(),
                eff_code,
                i64::try_from(level).unwrap_or(i64::MAX),
                tcl_core_types::CompletionOptionOrigin::ErrorMetadata,
                &[],
                error.as_ref(),
            );
            for (key, value) in overlay {
                let key = obj::Owned::fresh(new_string(&key));
                let value = match value {
                    OptionValue::Integer(integer) => {
                        obj::Owned::fresh(obj::new_wide_int_obj(integer))
                    }
                    OptionValue::Value(original) => original,
                };
                if let Some(error) = interp.native_execution_refusal() {
                    return Err(error);
                }
                let reached = working.set_member(key.as_ptr(), value.as_ptr());
                scope.currency().ensure_current_or_refuse()?;
                reached.map_err(|error| interp.refuse_completion_value_access(error))?;
            }
            drop(working);
            scope.currency().ensure_current_or_refuse()?;
            return finish_completion_options(interp, snapshot.into_value().into_native_unowned());
        }
        let retained: Vec<_> = planned
            .into_iter()
            .map(|(key, value)| {
                let key = carried
                    .iter()
                    .find(|pair| pair.key_bytes == key)
                    .map_or_else(
                        || crate::obj::Owned::fresh(new_string(&key)),
                        |pair| pair.key.clone(),
                    );
                let value = match value {
                    OptionValue::Integer(value) => {
                        crate::obj::Owned::fresh(new_string(value.to_string().as_bytes()))
                    }
                    OptionValue::Value(value) => value,
                };
                (key, value)
            })
            .collect();
        let pairs: Vec<_> = retained
            .iter()
            .map(|(key, value)| (key.as_ptr(), value.as_ptr()))
            .collect();
        finish_completion_options(interp, dict::new_dict_obj(&pairs))
    })();
    if let Err(first) = scope.currency().ensure_current_or_refuse() {
        if let Ok(options) = reached {
            drop_fresh(options);
        }
        return Err(first);
    }
    reached
}

// error

/// `error message ?errorInfo? ?errorCode?` — raise an error. With an explicit
/// non-empty `errorInfo`, the trace is pre-seeded with it and the `error`
/// command itself is **not** re-logged (`ERR_ALREADY_LOGGED`); otherwise the
/// `while executing` / `invoked from within` trace accumulates as the error
/// unwinds. `errorCode` defaults to `NONE`. (`tclProc.c` `Tcl_ErrorObjCmd`.)
fn error_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let Some(protocol) = interp.native_invocation_dialect().error_arguments() else {
        return interp.error(b"native error argument grammar is not selected");
    };
    if !protocol.accepts_len(argv.len().saturating_sub(1)) {
        let suffix = protocol.synopsis().split_once(' ').unwrap().1;
        return interp.wrong_args_for_invocation(argv, suffix.as_bytes());
    }
    if protocol == tcl_native_model::NativeErrorArguments::JimStackTrace {
        interp.set_result(argv[1]);
        if let Err(first) = interp.check_entered_native_operation() {
            return interp.refuse_native_execution(first);
        }
        if let Some(&trace) = argv.get(2) {
            if let Err(first) = interp.adopt_jim_stacktrace(obj::Owned::retain(trace)) {
                return interp.refuse_native_execution(first);
            }
        }
        return interp.set_error_state(b"NONE");
    }
    if interp
        .native_invocation_dialect()
        .native_error_variable_protocol()
        .is_some()
    {
        let flags: Vec<_> = [
            b"-code".as_slice(),
            b"error",
            b"-level",
            b"0",
            b"-errorinfo",
            b"-errorcode",
        ]
        .into_iter()
        .map(|bytes| obj::Owned::fresh(new_string(bytes)))
        .collect();
        let mut arguments = vec![
            flags[0].as_ptr(),
            flags[1].as_ptr(),
            flags[2].as_ptr(),
            flags[3].as_ptr(),
        ];
        if let Some(&info) = argv.get(2) {
            arguments.extend([flags[4].as_ptr(), info]);
        }
        if let Some(&code) = argv.get(3) {
            arguments.extend([flags[5].as_ptr(), code]);
        }
        arguments.push(argv[1]);
        return crate::return_options::command(interp, &arguments);
    }
    // An explicit `errorCode` arg is honoured verbatim — even when empty, it
    // reads back empty rather than the `NONE` default (error-4.5).
    let explicit_code = argv.len() == 4;
    let ecode = if explicit_code {
        obj_bytes(argv[3])
    } else {
        b"NONE".to_vec()
    };
    // An empty explicit info is treated as absent (C: zero-length info arg).
    let info = if argv.len() >= 3 {
        obj_bytes(argv[2])
    } else {
        Vec::new()
    };
    let msg = obj_bytes(argv[1]);
    let rc = if info.is_empty() {
        interp.set_error_state(&ecode)
    } else {
        match interp.publish_c84_error_command_info(&info, &ecode) {
            Ok(true) => Code::Error,
            Ok(false) => interp.raise_with_info(&msg, &info, &ecode),
            Err(first) => return interp.refuse_native_execution(first),
        }
    };
    if let Err(first) = interp.check_entered_native_operation() {
        return interp.refuse_native_execution(first);
    }
    if explicit_code {
        interp.publish_original_c84_error_code(argv[3]);
        if let Err(first) = interp.check_entered_native_operation() {
            return interp.refuse_native_execution(first);
        }
        interp.mark_error_code_explicit();
    }
    interp.set_result(argv[1]);
    if let Err(first) = interp.check_entered_native_operation() {
        return interp.refuse_native_execution(first);
    }
    rc
}

// try / throw

/// A parsed `try` clause. Original C variable lists and handler bodies remain
/// objects through body execution and fall-through selection. Completion codes
/// and trap prefixes are validated before the body runs.
struct Handler {
    /// The completion code an `on` clause matches (a `trap` is always `1`).
    code: i64,
    /// `true` for a `trap` clause (matches an error by `-errorcode` prefix).
    is_trap: bool,
    /// The `trap` errorcode prefix (a list); empty for `on`.
    pattern: Vec<u8>,
    /// The `[resultVar ?optionsVar?]` bind list.
    vars: HandlerVariables,
    /// The handler body, or `-` (see `is_dash`).
    script: *mut TclObj,
    /// Whether the body is the fall-through marker `-`.
    is_dash: bool,
}

enum HandlerVariables {
    Bytes(Vec<u8>),
    OriginalC {
        arguments: crate::interp::native_arguments::OriginalArguments,
        frame: crate::interp::native_arguments::OriginalArgumentFrame,
        protocol: tcl_syntax::native_string::NativeStringProtocol,
    },
}

impl HandlerVariables {
    fn parse(interp: &Interp, original: *mut TclObj) -> Result<Self, tcl_cmd_core::CmdError> {
        let Some(protocol) = interp.native_c_variable_name_protocol() else {
            return Ok(Self::Bytes(obj_bytes(original)));
        };
        let arguments =
            crate::interp::native_arguments::OriginalArguments::enter(interp, &[original])?;
        let frame = crate::interp::native_arguments::OriginalArgumentFrame::capture(interp);
        let selected = Self::OriginalC {
            arguments,
            frame,
            protocol: tcl_syntax::native_string::NativeStringProtocol::C(protocol.version()),
        };
        selected.current_c_members(interp)?;
        Ok(selected)
    }

    fn current_c_members(
        &self,
        interp: &Interp,
    ) -> Result<Vec<*mut TclObj>, tcl_cmd_core::CmdError> {
        let Self::OriginalC {
            arguments,
            frame,
            protocol,
        } = self
        else {
            unreachable!("only the original C list owner reaches this worker");
        };
        let original = arguments.original(0)?;
        let current = || {
            frame.check(interp, arguments)?;
            arguments.check_original_for(interp, 0, original)
        };
        crate::list::list_elements_native_using(original, *protocol, &current, &|error| {
            arguments.retain_refusal(error.into())
        })
    }
}

/// Map a `try`/`on` completion-code word (`ok`/`error`/`return`/`break`/
/// `continue` or an integer that fits a C `int`) to its numeric code.
fn code_word_to_int(spec: &[u8]) -> Option<i64> {
    use tcl_cmd_core::return_options::ReturnOptionsProtocol;
    ReturnOptionsProtocol::Tcl86Plus
        .named_completion_code(spec)
        .or_else(|| crate::interp::parse_completion_int(spec))
        .map(i64::from)
}

/// Does `pattern` (a list) match `errorcode` (a list) as a leading sublist?
/// An empty pattern matches any error (`trap {} ...`).
fn errorcode_prefix_match(pattern: &[u8], errorcode: &[u8]) -> bool {
    let pat = match crate::parse::split_list(pattern) {
        Ok(p) => p,
        Err(_) => return false,
    };
    let ec = crate::parse::split_list(errorcode).unwrap_or_default();
    tcl_cmd_core::return_options::trap_prefix_matches(&pat, &ec, |left, right| {
        Ok::<_, core::convert::Infallible>(left == right)
    })
    .unwrap_or_else(|never| match never {})
}

/// `try`'s handler-type words, in C table order (`TryObjCmd`'s `handlerNames`,
/// `tclCmdMZ.c`): `Tcl_GetIndexFromObj(…, "handler type", 0)`, so `f`/`o`/`t`
/// abbreviate and the empty word — a prefix of all three — is
/// `ambiguous handler type ""`. The type is resolved before the clause's
/// arity, as it is in C (`try {} x` → `bad handler type "x"`).
const HANDLER_TYPES: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("handler type", &[b"finally", b"on", b"trap"]);

fn try_clause_arguments(
    interp: &mut Interp,
    clause: tcl_registry::NativeTryClauseArgument,
    message: &[u8],
) -> Code {
    let Some(code) = interp
        .native_invocation_dialect()
        .try_clause_argument_error_code(clause)
    else {
        return interp.refuse_native_access(
            tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                "try clause arguments",
            ),
        );
    };
    interp.report_cmd_error(tcl_cmd_core::CmdError::with_error_code_bytes(message, code))
}

fn try_clause_failure(
    interp: &mut Interp,
    failure: tcl_registry::NativeTryClauseFailure,
    message: &[u8],
) -> Code {
    let Some(code) = interp
        .native_invocation_dialect()
        .try_clause_failure_error_code(failure)
    else {
        return interp.refuse_native_access(
            tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                "try clause failure",
            ),
        );
    };
    interp.report_cmd_error(tcl_cmd_core::CmdError::with_error_code_bytes(message, code))
}

/// `try body ?handler ...? ?finally script?` — structured exception handling
/// (TIP 329). Handlers are `on code varList script` and `trap pattern varList
/// script`, tried in order; the first match runs and its completion becomes the
/// `try` result. `finally` always runs; only an error from it overrides the
/// result. Modelled on `tclCmdMZ.c` `Tcl_TryObjCmd`.
fn try_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if interp.uses_jim_error_stack() {
        return crate::jim_try::command(interp, argv);
    }
    const USAGE: &[u8] = b"try body ?handler ...? ?finally script?";
    if argv.len() < 2 {
        return interp.wrong_args(USAGE);
    }
    let body = argv[1];

    let mut handlers: Vec<Handler> = Vec::new();
    let mut finally: Option<*mut TclObj> = None;
    let mut j = 2;
    while j < argv.len() {
        let handler_type = match interp.native_static_option_index(
            argv[j],
            HANDLER_TYPES.names(),
            false,
            "handler type",
        ) {
            Ok(i) => HANDLER_TYPES.names()[i],
            Err(m) => return interp.report_cmd_error(m),
        };
        match handler_type {
            b"finally" => {
                if j < argv.len() - 2 {
                    return try_clause_failure(
                        interp,
                        tcl_registry::NativeTryClauseFailure::FinallyNonterminal,
                        b"finally clause must be last",
                    );
                }
                if j == argv.len() - 1 {
                    return try_clause_arguments(
                        interp,
                        tcl_registry::NativeTryClauseArgument::Finally,
                        b"wrong # args to finally clause: must be \"... finally script\"",
                    );
                }
                finally = Some(argv[j + 1]);
                j += 2;
            }
            b"on" => {
                if j + 4 > argv.len() {
                    return try_clause_arguments(
                        interp,
                        tcl_registry::NativeTryClauseArgument::On,
                        b"wrong # args to on clause: must be \"... on code variableList script\"",
                    );
                }
                let code = match code_word_to_int(&obj_bytes(argv[j + 1])) {
                    Some(c) => c,
                    None => return bad_completion_code(interp, &obj_bytes(argv[j + 1])),
                };
                let script = argv[j + 3];
                let vars = match HandlerVariables::parse(interp, argv[j + 2]) {
                    Ok(vars) => vars,
                    Err(error) => return interp.report_cmd_error(error),
                };
                handlers.push(Handler {
                    code,
                    is_trap: false,
                    pattern: Vec::new(),
                    vars,
                    script,
                    is_dash: obj_bytes(script).as_slice() == b"-",
                });
                j += 4;
            }
            b"trap" => {
                if j + 4 > argv.len() {
                    return try_clause_arguments(interp, tcl_registry::NativeTryClauseArgument::Trap, b"wrong # args to trap clause: must be \"... trap pattern variableList script\"");
                }
                let pattern = obj_bytes(argv[j + 1]);
                if crate::parse::split_list(&pattern).is_err() {
                    let mut m = b"bad prefix '".to_vec();
                    m.extend_from_slice(tcl_core_types::c_string_extent(&pattern));
                    m.extend_from_slice(b"': must be a list");
                    return try_clause_failure(
                        interp,
                        tcl_registry::NativeTryClauseFailure::TrapPrefixFormat,
                        &m,
                    );
                }
                let script = argv[j + 3];
                let vars = match HandlerVariables::parse(interp, argv[j + 2]) {
                    Ok(vars) => vars,
                    Err(error) => return interp.report_cmd_error(error),
                };
                handlers.push(Handler {
                    code: 1,
                    is_trap: true,
                    pattern,
                    vars,
                    script,
                    is_dash: obj_bytes(script).as_slice() == b"-",
                });
                j += 4;
            }
            // Unreachable: `HANDLER_TYPES` has exactly the three arms above.
            other => {
                let mut m = b"bad handler type \"".to_vec();
                m.extend_from_slice(other);
                m.extend_from_slice(b"\": must be ");
                m.extend_from_slice(&tcl_cmd_core::prefix::choice_list_bytes(
                    HANDLER_TYPES.names(),
                ));
                return interp.set_error(&m);
            }
        }
    }
    // The last non-finally clause may not be a `-` fall-through (nothing follows).
    if handlers.last().is_some_and(|h| h.is_dash) {
        return try_clause_failure(
            interp,
            tcl_registry::NativeTryClauseFailure::BadFallthrough,
            b"last non-finally clause must not have a body of \"-\"",
        );
    }

    let literal_if_compiled = try_compiled_body(interp, argv);
    let literal_phase = literal_if_compiled.map(|_| true);
    if literal_if_compiled == Some(false) {
        crate::list::read_as_other_type(body);
    }
    // Run the body, snapshotting its completion code, result, and -errorcode.
    // `eval_control_body` recovers the body literal's TIP 280 source location so
    // an `info frame` inside reports the right `type source` line.
    let (body_code, skip_handler) = interp.eval_exception_body(body, literal_if_compiled);
    if interp.host_refusal_pending() {
        return Code::Error;
    }
    if skip_handler {
        return body_code;
    }
    let body_result = match interp.completion_result_bytes_checked() {
        Ok(result) => result,
        Err(error) => return interp.refuse_native_execution(error),
    };
    let errorcode = if body_code == Code::Error {
        match interp.error_code_bytes_checked() {
            Ok(code) => code,
            Err(error) => return interp.refuse_native_execution(error),
        }
    } else {
        Vec::new()
    };

    // Locate the first matching handler, then scan forward over `-` bodies to the
    // clause whose body actually runs (binding *that* clause's variables).
    let mut outcome_code = body_code;
    let mut outcome_result = body_result.clone();
    let mut binding_failed = false;
    let matched = handlers.iter().position(|h| {
        if h.is_trap {
            body_code == Code::Error && errorcode_prefix_match(&h.pattern, &errorcode)
        } else {
            h.code == body_code.as_int()
        }
    });
    if let Some(m) = matched {
        let mut b = m;
        while handlers[b].is_dash {
            b += 1; // guaranteed to terminate (the last body is not `-`)
        }
        // Build the body's options dict from the *live* body error/return state
        // (before it is published+reset). It is bound to the handler's optionsVar
        // and reused as the `-during` chain link if the handler itself throws
        // (TIP 329 exception chaining). Retained for the duration of the handler.
        let body_opts = match completion_options(interp, body_code) {
            Ok(options) => options,
            Err(error) => return interp.refuse_native_execution(error),
        };
        // SAFETY: keep `body_opts` alive across the handler eval / var binding.
        unsafe { obj::incr_ref_count(body_opts) };
        // Bind the running clause's variables: [resultVar ?optionsVar?]. A failed
        // bind becomes the outcome (and skips the handler body), but `finally`
        // still runs; the bind error chains to the body via `-during` (C's
        // `handlerFailed`).
        match bind_handler_vars(interp, &handlers[b].vars, &body_result, body_opts) {
            Ok(()) => {
                // The body's exception is now handled: publish + reset so the
                // handler starts with clean error state.
                if body_code == Code::Error {
                    interp.publish_and_reset_error();
                    if interp.host_refusal_pending() {
                        unsafe { obj::decr_ref_count(body_opts) };
                        return Code::Error;
                    }
                }
                let (code, skip_handler) =
                    interp.eval_exception_body(handlers[b].script, literal_phase);
                if skip_handler || interp.host_refusal_pending() {
                    unsafe { obj::decr_ref_count(body_opts) };
                    return if skip_handler { code } else { Code::Error };
                }
                outcome_code = code;
                outcome_result = interp.result_bytes();
                if outcome_code == Code::Error {
                    // The handler threw over the body's exception: chain it.
                    interp.set_during(body_opts);
                }
            }
            Err(()) => {
                outcome_code = Code::Error;
                binding_failed = true;
                if interp.host_refusal_pending() {
                    unsafe { obj::decr_ref_count(body_opts) };
                    return Code::Error;
                }
                outcome_result = interp.result_bytes();
                interp.set_during(body_opts);
            }
        }
        // SAFETY: release our hold; `set_during`/the optionsVar keep their own.
        unsafe { obj::decr_ref_count(body_opts) };
    }

    // `finally` always runs; only an exception from it overrides the result.
    if let Some(fin) = finally {
        // Capture the options that would propagate from the body/handler stage
        // (carrying any `-during` already chained) in case `finally` throws and
        // must chain them in turn.
        let prior_opts = match completion_options(interp, outcome_code) {
            Ok(options) => options,
            Err(error) => return interp.refuse_native_execution(error),
        };
        // SAFETY: keep `prior_opts` alive across the finally eval.
        unsafe { obj::incr_ref_count(prior_opts) };
        let (fc, skip_handler) = interp.eval_exception_body(fin, literal_phase);
        if interp.host_refusal_pending() {
            unsafe { obj::decr_ref_count(prior_opts) };
            return Code::Error;
        }
        if fc != Code::Ok {
            if fc == Code::Error && !skip_handler {
                interp.set_during(prior_opts); // chain the superseded exception
            } else {
                interp.clear_during(); // a non-error finally exception does not chain
            }
            // SAFETY: release our hold (`set_during` kept its own if it ran).
            unsafe { obj::decr_ref_count(prior_opts) };
            return fc; // finally's result is already the interp result
        }
        // SAFETY: finally completed OK — discard the speculative capture.
        unsafe { obj::decr_ref_count(prior_opts) };
    }

    interp.set_result_bytes(&outcome_result);
    // C's handlerFailed path installs its options with Tcl_SetReturnOptions,
    // so the failed variable binding is already logged.
    if binding_failed {
        if let Err(first) = interp.settle_error_info_as_logged() {
            return interp.refuse_native_execution(first);
        }
    }
    outcome_code
}

/// Whether the body of a `try` the release compiles is literal, and `None`
/// where it runs the command (`TclCompileTryCmd`): every handler's selector and
/// variable list literal, at most two plain variable names, a `trap` selector
/// a non-empty list, every handler and `finally` script literal, and a
/// handler only in a procedure body, whose compile makes its locals.
fn try_compiled_body(interp: &Interp, argv: &[*mut TclObj]) -> Option<bool> {
    let literal = interp.compiled_exception_words(argv)?;
    let mut j = 2;
    while j < argv.len() {
        let Ok(kind) = HANDLER_TYPES.index_of(&obj_bytes(argv[j])) else {
            return None;
        };
        if HANDLER_TYPES.names()[kind] == b"finally" {
            if !literal.get(j + 1).copied().unwrap_or(false) {
                return None;
            }
            j += 2;
            continue;
        }
        if !interp.compiles_locals() || !literal[j..].iter().take(4).all(|&word| word) {
            return None;
        }
        let (Some(&selector), Some(&vars)) = (argv.get(j + 1), argv.get(j + 2)) else {
            return None;
        };
        let names = crate::parse::split_list(&obj_bytes(vars));
        let selector_ok = HANDLER_TYPES.names()[kind] != b"trap"
            || crate::parse::split_list(&obj_bytes(selector)).is_ok_and(|codes| !codes.is_empty());
        if !selector_ok
            || !names.is_ok_and(|names| {
                names.len() <= 2 && names.iter().all(|name| is_local_scalar_name(name))
            })
        {
            return None;
        }
        j += 4;
    }
    Some(literal[1])
}

/// `bad completion code "X": must be ok, error, return, break, continue, or an
/// integer` — an unrecognised `on` code word.
fn bad_completion_code(interp: &mut Interp, word: &[u8]) -> Code {
    interp.set_error(&tcl_cmd_core::return_options::bad_completion_code_message(
        word,
    ))
}

/// Bind a `try` handler clause's `[resultVar ?optionsVar?]` to the body's result
/// and the prebuilt option dict (`body_opts`, retained into the variable).
/// `Err(())` if a variable can't be set (the interp error is left in place); the
/// result variable is set before the options variable, so a later failure still
/// leaves the result variable assigned (error-19.11).
fn bind_handler_vars(
    interp: &mut Interp,
    vars: &HandlerVariables,
    body_result: &[u8],
    body_opts: *mut TclObj,
) -> Result<(), ()> {
    if let HandlerVariables::OriginalC {
        arguments, frame, ..
    } = vars
    {
        for index in 0..2 {
            let members = vars.current_c_members(interp).map_err(|error| {
                interp.report_cmd_error(error);
            })?;
            let Some(&name) = members.get(index) else {
                break;
            };
            // The list may be the procedure's own name of the local, whose list
            // representation the lookup replaces.
            let _member = obj::Owned::retain(name);
            let original =
                crate::interp::native_arguments::OriginalArguments::enter(interp, &[name])
                    .map_err(|error| {
                        interp.report_cmd_error(error);
                    })?;
            let current = |interp: &Interp| {
                frame.check(interp, arguments)?;
                arguments.original(0)?;
                original.check_original_for(interp, 0, name)
            };
            current(interp).map_err(|error| {
                interp.report_cmd_error(error);
            })?;
            let value = if index == 0 {
                new_string(body_result)
            } else {
                body_opts
            };
            let fresh = (index == 0).then(|| obj::NativeObjectLifetime::retain(value));
            let discard = || {
                if let Some(fresh) = &fresh {
                    // A write trace may already have retired the fresh value.
                    if let Ok(original) = fresh.checked_ptr() {
                        drop_fresh(original);
                    }
                }
            };
            let observed = interp.clone();
            let assigned =
                interp.assign_original_c_variable_using(name, value, Some(&|| current(&observed)));
            if let Err(error) = current(interp) {
                discard();
                interp.report_cmd_error(error);
                return Err(());
            }
            if assigned.is_err() {
                discard();
                return Err(());
            }
        }
        return Ok(());
    }
    let HandlerVariables::Bytes(vars) = vars else {
        unreachable!("original C binding returned above");
    };
    let names = crate::parse::split_list(vars).unwrap_or_default();
    if let Some(rv) = names.first() {
        if !rv.is_empty() {
            let o = new_string(body_result);
            if let Err(e) = set_var_or_elem(interp, rv, o) {
                drop_fresh(o);
                crate::builtins::var_error(interp, rv, e);
                return Err(());
            }
        }
    }
    if let Some(ov) = names.get(1) {
        if let Err(e) = set_var_or_elem(interp, ov, body_opts) {
            crate::builtins::var_error(interp, ov, e);
            return Err(());
        }
    }
    Ok(())
}

/// `throw type message` — raise an error with `-errorcode type` (a non-empty
/// list). Equivalent to `return -code error -errorcode $type $message`.
fn throw_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args(b"throw type message");
    }
    let ecode = obj_bytes(argv[1]);
    match crate::parse::split_list(&ecode) {
        Ok(parts) if !parts.is_empty() => {}
        // A malformed type list reports the list parse error verbatim
        // (error-8.8/8.11); a well-formed but empty list is the type error.
        Ok(_) => {
            interp.set_result_bytes(b"type must be non-empty list");
            return interp.set_error_state(b"TCL OPERATION THROW BADEXCEPTION");
        }
        Err(e) => return interp.set_error(&crate::parse::list_error_message(&ecode, e)),
    }
    interp.set_result(argv[2]);
    // Like `return -code error -errorcode $type $msg`: set the code, let the
    // `while executing`/`invoked from within` trace accumulate as it unwinds.
    interp.set_error_state(&ecode)
}

#[cfg(test)]
mod tests {
    mod jim_capture_prefix;
    mod jim_output_name_stages;
    mod original_c_output_names;
    mod original_c_try_output_names;
    mod original_jim_output_keys;
    #[test]
    fn dynamic_catch_resets_error_state_in_all_six_native_engines() {
        use tcl_test_support::fixture::{oracle_release, tsv_rows};

        fn decode(hex: &str) -> Vec<u8> {
            hex.as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect()
        }
        let mut compared = 0;
        let fixture = include_str!("../tests/data/native_dynamic_catch_reset/windows.tsv");
        for (_, fields) in tsv_rows::<4>(fixture) {
            let engine = if fields[0] == "jim" {
                "jim"
            } else {
                oracle_release(fields[0])
                    .expect("modelled release")
                    .dialect_profile_name()
            };
            let mut interp = crate::interp::Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect(engine),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            assert_eq!(
                interp.eval_str(&decode(fields[1])).as_int(),
                fields[2].parse::<i64>().unwrap(),
                "{engine}"
            );
            assert_eq!(interp.result_bytes(), decode(fields[3]), "{engine}");
            assert!(!interp.host_refusal_pending(), "{engine}");
            compared += 1;
        }
        assert_eq!(compared, 6);
    }
    use crate::counters;
    use crate::interp::{Code, Interp};

    fn leak_free(body: impl FnOnce(&mut Interp)) {
        counters::reset();
        {
            let mut interp = Interp::new();
            body(&mut interp);
        }
        assert_eq!(
            counters::finalize(),
            0,
            "residual: {} objs, {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
    }

    fn run(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?}; native refusal {:?}; result {:?}",
            String::from_utf8_lossy(src),
            i.native_execution_refusal(),
            i.result_bytes()
        );
        i.result_bytes()
    }

    /// `try`'s handler-type word is a `Tcl_GetIndexFromObj(…,
    /// "handler type", 0)` table, so the three types abbreviate and the empty
    /// word — a prefix of all three — is `ambiguous handler type ""`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   try {} o error {} {}  -> {}   ;  try {} f {} -> {}  ;  try {} t {} {} {} -> {}
    ///   try {} {} error {} {} -> ambiguous handler type "": must be finally, on, or trap
    ///   try {} x              -> bad handler type "x": … (the type precedes the arity)
    #[test]
    fn try_handler_type_resolves_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be finally, on, or trap";
        leak_free(|i| {
            // Unique prefixes resolve to their clause grammar.
            assert_eq!(run(i, b"try {set x ok} o error {} {set x h}"), b"ok");
            assert_eq!(run(i, b"try {set x ok} f {set y 1}"), b"ok");
            assert_eq!(run(i, b"try {set x ok} t {} {} {set x h}"), b"ok");
            for (script, cause) in [
                ("try {} trap [format %c 123] m {}", "TRAP EXNFORMAT"),
                ("try {} finally {} on ok m {}", "FINALLY NONTERMINAL"),
                ("try {} on ok m -", "BADFALLTHROUGH"),
            ] {
                let script = format!("catch {{{script}}} m o; dict get $o -errorcode");
                assert_eq!(
                    run(i, script.as_bytes()),
                    format!("TCL OPERATION TRY {cause}").as_bytes()
                );
            }
            // The empty word prefixes all three ⇒ ambiguous.
            assert_eq!(i.eval_str(b"try good {} error {} {x}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous handler type \"\": {MUST}").as_bytes()
            );
            // The type is resolved before the clause's arity.
            assert_eq!(i.eval_str(b"try good x"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("bad handler type \"x\": {MUST}").as_bytes()
            );
        });
    }

    #[test]
    fn exit_records_code_and_is_uncatchable() {
        leak_free(|i| {
            // `exit N` records the code and unwinds (never terminates the host).
            assert_eq!(i.eval_str(b"exit 7"), Code::Error);
            assert_eq!(i.take_exit(), Some(7));
            // Default code is 0.
            assert_eq!(i.eval_str(b"exit"), Code::Error);
            assert_eq!(i.take_exit(), Some(0));
            // Uncatchable: `catch {exit}` re-propagates, so the trailing command
            // never runs.
            assert_eq!(i.eval_str(b"catch {exit 5}; set marker ran"), Code::Error);
            assert_eq!(i.take_exit(), Some(5));
            assert_eq!(run(i, b"info exists marker"), b"0");
            // A non-integer code is the standard error; no exit is pending.
            assert_eq!(i.eval_str(b"exit foo"), Code::Error);
            assert_eq!(i.take_exit(), None);
            assert_eq!(i.result_bytes(), b"expected integer but got \"foo\"");
            // Arity.
            assert_eq!(i.eval_str(b"exit a b"), Code::Error);
            assert_eq!(i.take_exit(), None);
        });
    }

    #[test]
    fn catch_success_and_error_codes() {
        leak_free(|i| {
            // success → code 0, result var = body result (no tower needed).
            assert_eq!(run(i, b"catch {set z 2} m"), b"0");
            assert_eq!(run(i, b"set m"), b"2");
            // error → code 1, result var = error message.
            assert_eq!(run(i, b"catch {error boom} m"), b"1");
            assert_eq!(run(i, b"set m"), b"boom");
            // a no-such-variable read is caught too.
            assert_eq!(run(i, b"catch {set nope} m"), b"1");
            assert_eq!(run(i, b"set m"), b"can't read \"nope\": no such variable");
            // break/continue propagate their codes through catch.
            assert_eq!(run(i, b"catch {break} m"), b"3");
            assert_eq!(run(i, b"catch {continue} m"), b"4");
            i.eval_str(b"unset m");
        });
    }

    #[test]
    fn error_stamps_globals() {
        leak_free(|i| {
            // A bare `error` with no info accumulates the source trace as it
            // unwinds (verified byte-for-byte vs tclsh 9.0).
            assert_eq!(run(i, b"catch {error oops}"), b"1");
            assert_eq!(run(i, b"set ::errorCode"), b"NONE");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"oops\n    while executing\n\"error oops\""
            );
            // explicit info + code: the info is the trace verbatim (the `error`
            // command itself is not re-logged — ERR_ALREADY_LOGGED).
            assert_eq!(run(i, b"catch {error msg myinfo MYCODE}"), b"1");
            assert_eq!(run(i, b"set ::errorInfo"), b"myinfo");
            assert_eq!(run(i, b"set ::errorCode"), b"MYCODE");
            i.eval_str(b"unset ::errorInfo ::errorCode");
        });
    }

    /// The incremental `::errorInfo` stack trace (`while executing` / `invoked
    /// from within` / `(procedure "x" line N)` …), every expected string
    /// captured from real tclsh 9.0. See `proc-call-and-stack-traces.md` PC-4.
    #[test]
    fn error_info_stack_traces() {
        leak_free(|i| {
            // naming.runtime.original-command-source-extent
            // docs/design/analysis/name-resolution-proofs/runtime-original-command-source-extent.md
            // The worked example: proc body error → proc frame → call frame.
            // The public Read invokes the native hidden error-global observer.
            run(i, b"proc p {} { error foo }");
            assert_eq!(i.eval_str(b"p"), Code::Error);
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"foo\n    while executing\n\"error foo \"\n    (procedure \"p\" line 1)\n    invoked from within\n\"p\""
            );
            // Multi-line body: the proc frame cites the body-relative line (3).
            run(i, b"proc q {} {\n    set x 1\n    error boom\n}");
            i.eval_str(b"catch q");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"boom\n    while executing\n\"error boom\"\n    (procedure \"q\" line 3)\n    invoked from within\n\"q\""
            );
            // Nested command substitution: the `[inner]` subst is logged, the
            // enclosing `set y [inner]` is suppressed.
            run(i, b"proc inner {} { error deep }");
            run(i, b"proc outer {} { set y [inner] }");
            i.eval_str(b"catch outer");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"deep\n    while executing\n\"error deep \"\n    (procedure \"inner\" line 1)\n    invoked from within\n\"inner\"\n    (procedure \"outer\" line 1)\n    invoked from within\n\"outer\""
            );
            // apply → a `(lambda term "..." line N)` frame.
            i.eval_str(b"catch { apply {{} { error fromLambda }} }");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"fromLambda\n    while executing\n\"error fromLambda \"\n    (lambda term \"{} { error fromLambda }\" line 1)\n    invoked from within\n\"apply {{} { error fromLambda }} \""
            );
            i.eval_str(b"unset -nocomplain ::errorInfo ::errorCode x y");
        });
    }

    /// `eval`/`uplevel`/`foreach` add a `("<cmd>" body line N)` frame; inline
    /// `if`/`while`/`for`/`switch` do not (tclsh 9.0).
    // Needs the numeric tower: the inline-`if` frame case dispatches `if`.
    #[cfg(have_tommath)]
    #[test]
    fn body_frame_commands() {
        leak_free(|i| {
            i.eval_str(b"catch { eval { error e } }");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"e\n    while executing\n\"error e \"\n    (\"eval\" body line 1)\n    invoked from within\n\"eval { error e } \""
            );
            i.eval_str(b"catch { foreach z {1} { error f } }");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"f\n    while executing\n\"error f \"\n    (\"foreach\" body line 1)\n    invoked from within\n\"foreach z {1} { error f } \""
            );
            // inline `if`: only the body command, no `if` frame.
            i.eval_str(b"catch { if {1} { error x } }");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"x\n    while executing\n\"error x \""
            );
            // `foreach` inside a proc is inlined (no foreach frame) — only the
            // proc frame; the top-level foreach above did show a frame.
            run(i, b"proc fe {} { foreach x {1} { error e } }");
            i.eval_str(b"catch fe");
            assert_eq!(
                run(i, b"set ::errorInfo"),
                b"e\n    while executing\n\"error e \"\n    (procedure \"fe\" line 1)\n    invoked from within\n\"fe\""
            );
            i.eval_str(b"unset -nocomplain ::errorInfo ::errorCode");
        });
    }

    #[test]
    fn try_on_and_trap_and_finally() {
        leak_free(|i| {
            // on ok: the body succeeded; handler result becomes try's result.
            assert_eq!(run(i, b"try {set x 7} on ok {} {set y done}"), b"done");
            // on error msg: binds the result, runs the handler.
            assert_eq!(run(i, b"try {error boom} on error msg {set msg}"), b"boom");
            // trap: matches on the -errorcode leading sublist.
            assert_eq!(
                run(
                    i,
                    b"try {throw {POSIX EACCES} denied} trap {POSIX EACCES} {} {set r trapped}"
                ),
                b"trapped"
            );
            // no handler matches → the body's error propagates.
            assert_eq!(
                i.eval_str(b"try {error nope} on break {} {set r x}"),
                Code::Error
            );
            assert_eq!(i.result_bytes(), b"nope");
            // finally always runs; an OK finally doesn't change the result.
            assert_eq!(
                run(
                    i,
                    b"set fin 0; set v [try {set z 1} finally {set fin 1}]; list $v $fin"
                ),
                b"1 1"
            );
            i.eval_str(b"unset -nocomplain x msg r fin v z ::errorInfo ::errorCode");
        });
    }

    #[test]
    fn throw_sets_errorcode() {
        leak_free(|i| {
            assert_eq!(run(i, b"catch {throw {MY CODE} boom} m o"), b"1");
            assert_eq!(run(i, b"set m"), b"boom");
            assert_eq!(run(i, b"dict get $o -errorcode"), b"MY CODE");
            // an empty type is rejected.
            assert_eq!(i.eval_str(b"throw {} msg"), Code::Error);
            assert_eq!(i.result_bytes(), b"type must be non-empty list");
            i.eval_str(b"unset -nocomplain m o ::errorInfo ::errorCode");
        });
    }

    #[test]
    fn catch_options_dict() {
        leak_free(|i| {
            run(i, b"catch {error boom mycode MYERR} m o");
            // -code/-level always present; -errorcode/-errorinfo on error.
            assert_eq!(run(i, b"dict get $o -code"), b"1");
            assert_eq!(run(i, b"dict get $o -level"), b"0");
            assert_eq!(run(i, b"dict get $o -errorcode"), b"MYERR");
            assert_eq!(run(i, b"dict get $o -errorinfo"), b"mycode");
            // success path: -code 0.
            run(i, b"catch {set x 5} m o");
            assert_eq!(run(i, b"dict get $o -code"), b"0");
            i.eval_str(b"unset m o x ::errorInfo ::errorCode");
        });
    }

    #[test]
    fn explicit_errorinfo_retains_the_prior_error_stack() {
        leak_free(|i| {
            assert_eq!(run(i, b"catch {error first} m o"), b"1");
            let prior = run(i, b"dict get $o -errorstack");
            assert!(!prior.is_empty());

            assert_eq!(
                run(
                    i,
                    b"catch {return -level 0 -code error -errorinfo I second} m o"
                ),
                b"1"
            );
            assert_eq!(run(i, b"dict get $o -errorstack"), prior);
            assert_eq!(run(i, b"info errorstack"), prior);
            i.eval_str(b"unset -nocomplain m o ::errorInfo ::errorCode");
        });
    }

    /// A pre-TIP runtime still preserves `-errorstack` as an arbitrary custom
    /// return option; only synthesis and validation of its TIP 348 meaning are
    /// release-gated. Other custom pairs take the same shared path. (8.4's
    /// `catch` takes no options variable.)
    #[test]
    fn catch_preserves_custom_return_options_on_legacy_releases() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_5);
            assert_eq!(run(i, b"catch {return -bar soom} m o"), b"2");
            assert_eq!(run(i, b"set o"), b"-bar soom -code 0 -level 1");

            assert_eq!(run(i, b"catch {return -errorstack odd} m o"), b"2");
            assert_eq!(run(i, b"set o"), b"-errorstack odd -code 0 -level 1");
            i.eval_str(b"unset -nocomplain m o");
        });
    }

    #[test]
    fn catch_arity_rejects_before_body_under_legacy_c() {
        for release in tcl_dialect::TclVersion::ALL {
            leak_free(|interp| {
                interp.set_runtime_version(release);
                let result = run(interp, b"set ::hit 0; set code [catch {catch {set ::hit 1} result options} error]; list $code $::hit");
                assert_eq!(
                    result,
                    if release == tcl_dialect::TclVersion::V8_4 {
                        b"1 0"
                    } else {
                        b"0 1"
                    }
                );
            });
        }
    }

    #[test]
    fn automatic_jim_error_stacks_match_the_actual_native_interpreter() {
        // naming.source.jim-original-source-entry
        // docs/design/analysis/name-resolution-proofs/jim-original-source-entry.md
        let Some(reference) = tcl_test_support::locate_jimsh().expect("Jim oracle discovery")
        else {
            return;
        };
        let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
        for (name, script) in tcl_test_support::automatic_errors::JIM_AUTOMATIC_ERROR_CASES {
            let source = format!("puts [eval {{{script}}}]\n");
            let expected = tcl_test_support::run_script(&reference.path, source.as_bytes())
                .expect("native Jim")
                .strict_text()
                .expect("native observation");
            counters::reset();
            {
                let mut interp = Interp::with_native_core(
                    crate::interp::default_host(),
                    profile,
                    tcl_registry::special_vars::NativeBootstrapInputs::default(),
                )
                .expect("selected original Jim constructor");
                assert_eq!(
                    interp.eval_sourced(script.as_bytes(), b"stdin"),
                    Code::Ok,
                    "{name}: {}",
                    String::from_utf8_lossy(&interp.result_bytes())
                );
                assert_eq!(interp.result_bytes(), expected.as_bytes(), "{name}");
            }
            assert_eq!(
                counters::finalize(),
                0,
                "{name}: original source owner leaks"
            );
            assert_eq!(counters::double_free_count(), 0);
        }
    }

    #[test]
    fn jim_automatic_stack_uses_evaluation_receipts_before_unwinding() {
        let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
        leak_free(|interp| {
            interp.set_dialect_profile(profile);
            for (script, expected) in [
                (b"catch {error BOOM} r o; dict get $o -errorinfo".as_slice(), b"{} {} 1 {error BOOM}".as_slice()),
                (b"proc fail {} {error BOOM}; catch {fail} r o; dict get $o -errorinfo".as_slice(), b"fail {} 1 {error BOOM} {} {} 1 fail".as_slice()),
                (b"proc inner {x} {error $x}; proc outer {} {inner BOOM}; catch {outer} r o; dict get $o -errorinfo".as_slice(), b"inner {} 1 {error BOOM} outer {} 1 {inner BOOM} {} {} 1 outer".as_slice()),
                (b"rename fail saved; catch {saved} r o; dict get $o -errorinfo".as_slice(), b"saved {} 1 {error BOOM} {} {} 1 saved".as_slice()),
                (b"proc fail {} {missingCommand BOOM}; catch {fail} r o; dict get $o -errorinfo".as_slice(), b"fail {} 1 {} {} {} 1 fail".as_slice()),
                (b"proc fail {} {return -code error BOOM}; catch {fail} r o; dict get $o -errorinfo".as_slice(), b"{} {} 1 fail".as_slice()),
            ] {
                assert_eq!(run(interp, script), expected, "{}", String::from_utf8_lossy(script));
            }
        });
    }

    #[test]
    fn native_jim_error_keeps_raw_stack_trace_and_does_not_publish_c_globals() {
        let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
        leak_free(|interp| {
            interp.set_dialect_profile(profile);
            assert_eq!(run(interp, b"set ::errorCode KEEP; set ::errorInfo KEEP; catch {error BOOM {P file 3}} result options; list $result [dict get $options -errorinfo] [dict get $options -errorcode] $::errorCode $::errorInfo"), b"BOOM {P file 3} NONE NONE KEEP");
            assert_eq!(
                run(interp, b"catch {error BOOM TRACE CODE} result; set result"),
                b"wrong # args: should be \"error message ?stacktrace?\""
            );
        });
    }

    #[test]
    fn jim_catch_switches_and_process_exit_use_native_completion_protocol() {
        let profile = Box::leak(Box::new(tcl_dialect::DialectProfile::projected_from_point(
            "jim",
            &[],
            "Jim",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
        )));
        leak_free(|interp| {
            interp.set_dialect_profile(profile);
            assert_eq!(run(interp, b"set ::hit 0; set code [catch {catch -bogus {set ::hit 1}} result]; list $code $::hit"), b"1 0");
            assert_eq!(run(interp, b"set code [catch {catch -noerror {error E} result} message]; list $code $message"), b"1 E");
            assert_eq!(run(interp, b"catch -exit {exit 12} result options; list $result [dict get $options -code] [dict get $options -level]"), b"12 6 0");
            assert!(!interp.exit_pending());
            assert_eq!(
                run(
                    interp,
                    b"catch -- {set ::hit 2} result options ignored; list $result $::hit"
                ),
                b"2 2"
            );
            assert_eq!(
                run(interp, b"catch {return result} {} {}; info exists {}"),
                b"0"
            );
        });
    }

    /// 8.4's `catch` takes the result variable alone, as the registry's
    /// arity window for the release says.
    #[test]
    fn eight_four_catch_takes_no_options_variable() {
        use tcl_dialect::TclVersion;

        leak_free(|i| {
            i.set_runtime_version(TclVersion::V8_4);
            assert_eq!(
                run(i, b"list [catch {catch {set x 1} r o} m] $m $::errorCode"),
                b"1 {wrong # args: should be \"catch command ?varName?\"} NONE"
            );
            assert_eq!(run(i, b"list [catch {set x 1} r] $r"), b"0 1");
            i.eval_str(b"unset -nocomplain m r x");
        });
    }
}
