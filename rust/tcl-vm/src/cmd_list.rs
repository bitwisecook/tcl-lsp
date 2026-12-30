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

//! List builtins, reusing `tcl_syntax::list` for split/merge semantics.

use tcl_cmd_core::list as list_core;
use tcl_runtime_api::Completion;

use crate::command::err_with_code;
use crate::interp::{Vm, err, err_wrong_args, ok};
use crate::value::Value;

/// Map a portable `tcl-cmd-core` result onto the VM's `Completion`.
fn adapt(
    vm: &mut Vm,
    command: impl FnOnce(&mut Vm) -> Result<Value, tcl_cmd_core::CmdError>,
) -> Completion<Value> {
    match command(vm) {
        Ok(v) => ok(v),
        Err(e) => vm.cmd_error(e),
    }
}

use tcl_cmd_core::regex::OriginalRegexConsumerError;

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("list", cmd_list);
    vm.register_stock_builtin("llength", cmd_llength);
    vm.register_stock_builtin("lindex", cmd_lindex);
    vm.register_stock_builtin("lrange", cmd_lrange);
    vm.register_stock_builtin("lappend", cmd_lappend);
    vm.register_stock_builtin("lassign", cmd_lassign);
    vm.register_stock_builtin("lreverse", cmd_lreverse);
    vm.register_stock_builtin("lremove", cmd_lremove);
    vm.register_stock_builtin("lrepeat", cmd_lrepeat);
    vm.register_stock_builtin("linsert", cmd_linsert);
    vm.register_stock_builtin("lreplace", cmd_lreplace);
    vm.register_stock_builtin("ledit", cmd_ledit);
    vm.register_stock_builtin("lset", cmd_lset);
    vm.register_stock_builtin("lpop", cmd_lpop);
    vm.register_stock_builtin("lsearch", cmd_lsearch);
    vm.register_stock_builtin("lsort", cmd_lsort);
    vm.register_stock_builtin("concat", cmd_concat);
    vm.register_stock_builtin("join", cmd_join);
    vm.register_stock_builtin("split", cmd_split);
}

fn as_list(vm: &mut Vm, v: &Value) -> Result<crate::NativeListItems, Completion<Value>> {
    v.as_list()
        .map_err(|error| crate::command::completion_from_tcl_error(vm, error))
}

fn cmd_list(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    ok(list_core::list(vm, args))
}

fn cmd_llength(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [l] => adapt(vm, |vm| list_core::llength(vm, l)),
        _ => err_wrong_args(vm, "llength list"),
    }
}

fn cmd_lindex(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((list, idxs)) = args.split_first() else {
        return err_wrong_args(
            vm,
            vm.native_invocation_dialect()
                .list_index_usage()
                .unwrap_or("lindex list ?index ...?"),
        );
    };
    adapt(vm, |vm| vm.original_list_index(list, idxs, true))
}

fn cmd_lrange(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [list, from, to] = args else {
        return err_wrong_args(vm, "lrange list first last");
    };
    adapt(vm, |vm| vm.original_list_range(list, from, to))
}

fn cmd_lappend(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((name, values)) = args.split_first() else {
        return err_wrong_args(vm, "lappend varName ?value ...?");
    };
    let name = match vm.native_name_operand_bytes_checked(name) {
        Ok(name) => name,
        Err(error) => {
            return crate::command::completion_from_cmd_error(vm, error);
        }
    };
    if !values.is_empty() {
        return match vm.lappend_list_update_bytes(&name, None, values) {
            Ok(updated) => {
                Completion::new(tcl_runtime_api::Code::Ok, updated.value, updated.options)
            }
            Err(completion) => completion,
        };
    }
    let (current, read_options) = match vm.read_variable_unreported_bytes(&name) {
        Ok(Ok(value)) => (Some(value), Value::empty()),
        Ok(Err(options)) => (None, options),
        Err(completion) => return completion,
    };
    if let Err(failure) = vm.retain_variable_read_error_code(&read_options) {
        return failure;
    }
    let value = match current {
        Some(value) => match tcl_native_model::native_compilation::NativeAppendKind::List
            .validates_empty_result(vm.native_invocation_dialect())
        {
            Some(false) => value,
            Some(true) => match as_list(vm, &value) {
                Ok(_) => value,
                Err(error) => return error,
            },
            None => {
                return vm.refuse_host_command(
                    "empty list-append validation policy is not selected".into(),
                );
            }
        },
        None => match vm.store_var_result_bytes(&name, Value::empty()) {
            Ok(value) => value,
            Err(completion) => return completion,
        },
    };
    let updated = match vm.variable_update_result(value, &read_options) {
        Ok(updated) => updated,
        Err(failure) => return failure,
    };
    Completion::new(tcl_runtime_api::Code::Ok, updated.value, updated.options)
}

fn cmd_lassign(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(grammar) = vm.native_invocation_dialect().list_assignment_invocation() else {
        return vm.refuse_host_command("list-assignment invocation grammar is not selected".into());
    };
    if !grammar.accepts(args.len()) {
        return err_wrong_args(vm, grammar.usage());
    }
    let Some((list, names)) = args.split_first() else {
        return err_wrong_args(vm, grammar.usage());
    };
    let items = match as_list(vm, list) {
        Ok(i) => i,
        Err(c) => return c,
    };
    for (i, name) in names.iter().enumerate() {
        let v = items.get(i).cloned().unwrap_or_else(Value::empty);
        if let Err(e) = vm.set_var(&name.to_str(), v) {
            return e;
        }
    }
    // Return the unassigned remainder.
    let rest = if names.len() < items.len() {
        items[names.len()..].to_vec()
    } else {
        Vec::new()
    };
    ok(Value::list(rest))
}

fn cmd_lreverse(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [l] => adapt(vm, |vm| list_core::lreverse(vm, l)),
        _ => err_wrong_args(vm, "lreverse list"),
    }
}

fn cmd_lremove(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [list, indices @ ..] = args else {
        return err_wrong_args(vm, "lremove list ?index ...?");
    };
    adapt(vm, |vm| list_core::lremove(vm, list, indices))
}

fn cmd_lrepeat(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm
        .actual_native_string_protocol()
        .and_then(tcl_syntax::native_string::NativeStringProtocol::tcl_version);
    if let Some(usage) = list_core::lrepeat_usage_error(args.len(), version) {
        return err_wrong_args(vm, usage);
    }
    adapt(vm, |vm| {
        list_core::lrepeat_for_release(vm, &args[0], &args[1..], version)
    })
}

fn cmd_linsert(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [list, index, elems @ ..] = args else {
        return err_wrong_args(vm, "linsert list index ?element ...?");
    };
    adapt(vm, |vm| list_core::linsert(vm, list, index, elems))
}

fn cmd_lreplace(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    let [list, from, to, rest @ ..] = args else {
        return err_wrong_args(
            vm,
            if release < tcl_dialect::TclVersion::V8_6 {
                "lreplace list first last ?element element ...?"
            } else {
                "lreplace list first last ?element ...?"
            },
        );
    };
    adapt(vm, |vm| {
        list_core::lreplace_for(vm, list, from, to, rest, Some(release))
    })
}

/// `ledit listVar first last ?element ...?` — the in-place `lreplace` (Tcl 9)
/// over the shared [`list_core::ledit`] core: replace the `first..last` range of
/// the list held in `listVar` with the given elements, store the result back
/// into the variable, and return it. The write goes through `var_set`, so it
/// fires the variable's write traces.
fn cmd_ledit(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name, from, to, rest @ ..] = args else {
        return err_wrong_args(vm, "ledit listVar first last ?element ...?");
    };
    let n = name.to_str();
    let Some(cur) = vm.var_get(&n) else {
        return vm.read_miss_completion_bytes_from(vm.current_level(), n.as_bytes());
    };
    let release = vm.runtime_version();
    let result = match list_core::ledit(vm, &cur, from, to, rest, release) {
        Ok(v) => v,
        Err(e) => return vm.cmd_error(e),
    };
    match vm.store_var_result(&n, result) {
        Ok(stored) => ok(stored),
        Err(e) => e,
    }
}

/// `lset listVar ?index ...? newValue` — the runtime form of `lset` (the
/// compiler inlines the common compiled cases via `LSET_LIST`/`LSET_FLAT`; this
/// builtin is the fallback for the dynamic / wrong-arg / non-proc paths) over
/// the shared [`list_core::lset`] core, as the emulated release computes it. It
/// always reads the variable first (so a no-index `lset x v` on an undefined
/// `x` still reports `can't read`).
fn cmd_lset(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if args.len() < 2 {
        return err_wrong_args(vm, "lset listVar ?index? ?index ...? value");
    }
    let n = args[0].to_str();
    let value = args.last().expect("args.len() >= 2");
    let indices = &args[1..args.len() - 1];
    let Some(cur) = vm.var_get(&n) else {
        return vm.read_miss_completion_bytes_from(vm.current_level(), n.as_bytes());
    };
    let release = vm.runtime_version();
    let new = match list_core::lset(vm, &cur, indices, value.clone(), release) {
        Ok(r) => r,
        Err(e) => return vm.cmd_error(e),
    };
    match vm.store_var_result(&n, new) {
        Ok(stored) => ok(stored),
        Err(e) => e,
    }
}

/// `lpop listVar ?index ...?` — remove and return an element of the list held
/// in `listVar` (Tcl 9) over the shared [`list_core::lpop`] core, defaulting to
/// the last element. With several indices it descends into nested sublists and
/// removes the deepest element. The trimmed list is stored back (firing write
/// traces).
fn cmd_lpop(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((name, indices)) = args.split_first() else {
        return err_wrong_args(vm, "lpop listvar ?index?");
    };
    let n = name.to_str();
    let Some(cur) = vm.var_get(&n) else {
        return vm.read_miss_completion_bytes_from(vm.current_level(), n.as_bytes());
    };
    let release = vm.runtime_version();
    let (removed, rest) = match list_core::lpop(vm, &cur, indices, release) {
        Ok(r) => r,
        Err(e) => return vm.cmd_error(e),
    };
    // The old list may be the element's only other owner.
    let removed = removed.into_native_reference();
    if let Err(e) = vm.var_set(&n, rest) {
        return e;
    }
    ok(removed)
}

/// `lsearch ?-option value ...? list pattern` — a thin adapter over the shared
/// [`tcl_cmd_core::lsearch`] core, driven by the VM's `regex`-crate engine for
/// `-regexp`, retaining selected guest error metadata and host refusals.
fn cmd_lsearch(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    if vm
        .actual_native_invocation_dialect()
        .native_jim_regex_protocol()
        .is_some()
    {
        use tcl_cmd_core::native_jim_lsearch::JimLsearchError;
        return match tcl_cmd_core::native_jim_lsearch::lsearch(
            vm,
            args,
            crate::cmd_regexp::invoke_jim_match_command,
        ) {
            Ok(value) => ok(value),
            Err(JimLsearchError::Command(error)) => {
                crate::command::completion_from_cmd_error(vm, error)
            }
            Err(JimLsearchError::Callback(mut completion)) => {
                completion.code = tcl_runtime_api::Code::Error;
                completion
            }
            Err(JimLsearchError::NegativeMatch) => match vm
                .with_native_interp_result(|value| value.native_lifetime_lease().into_value())
            {
                Ok(value) => Completion::new(tcl_runtime_api::Code::Error, value, Value::empty()),
                Err(error) => crate::command::completion_from_cmd_error(vm, error.into()),
            },
            Err(JimLsearchError::Usage) => err_wrong_args(vm, "lsearch ?options? list pattern"),
        };
    }
    let version = vm.runtime_version();
    match tcl_cmd_core::lsearch::lsearch_original_with_jim::<
        Vm,
        crate::cmd_regexp::CrateEngine,
        Completion<Value>,
    >(vm, args, version, crate::cmd_regexp::invoke_jim_regexp)
    {
        Ok(value) => ok(value),
        Err(OriginalRegexConsumerError::Callback(completion)) => completion,
        Err(OriginalRegexConsumerError::Command(error)) if error.command_error.is_some() => {
            crate::command::completion_from_cmd_error(vm, error.command_error.unwrap())
        }
        Err(OriginalRegexConsumerError::Command(error)) => match error.native_access_refusal {
            Some(error) => vm.refuse_host_command(error.to_string()),
            None => Completion::new(
                tcl_runtime_api::Code::Error,
                Value::from_string_bytes(error.message),
                Value::empty(),
            ),
        },
    }
}

impl tcl_cmd_core::native_jim_lsearch::NativeJimLsearchObjects for Vm {
    type Hold = Value;
    type Accumulator = Value;
    fn jim_search_bytes(
        &mut self,
        value: &Value,
    ) -> Result<std::rc::Rc<[u8]>, tcl_syntax::value::ValueError> {
        value.bind_native_jim_context(&self.native_jim_object_context()?)?;
        value
            .native_string_bytes(tcl_syntax::native_string::NativeStringProtocol::Jim084)
            .map_err(|error| {
                tcl_syntax::value::ValueError::NativeStringAccess(
                    tcl_syntax::raw_string::NativeStringAccessError::Unavailable(error),
                )
            })
    }
    fn jim_search_character_count(
        &mut self,
        value: &Value,
    ) -> Result<usize, tcl_syntax::value::ValueError> {
        value.native_character_count_with_protocol(
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
            tcl_native_model::native_string_length::NativeStringLengthRepresentation::JimCachedString,
        )
    }
    fn jim_search_option(&mut self, original: &Value) -> Result<usize, tcl_cmd_core::CmdError> {
        let table =
            tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
                &tcl_cmd_core::native_jim_lsearch::OPTIONS,
            );
        match self.native_jim_enum_from_original_checked(
            original,
            &table,
            tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(true),
            None,
        )? {
            Ok(index) => Ok(index),
            Err(message) => Err(
                tcl_cmd_core::CmdError::new_bytes(message.unwrap_or_default())
                    .with_native_string_result(
                        tcl_syntax::native_string::NativeStringProtocol::Jim084,
                    ),
            ),
        }
    }
    fn jim_search_hold(&mut self, value: &Value) -> Result<Value, tcl_syntax::value::ValueError> {
        value.check_native_header()?;
        Ok(value.clone().into_native_reference())
    }
    fn jim_search_borrow(&self, value: &Value) -> Value {
        value.native_lifetime_lease().into_value()
    }
    fn jim_search_elements(
        &mut self,
        value: &Value,
    ) -> Result<Vec<Value>, tcl_syntax::value::ValueError> {
        Ok(self
            .native_object_list_elements_in(
                value,
                tcl_syntax::native_string::NativeStringProtocol::Jim084,
            )?
            .iter()
            .map(|value| value.native_lifetime_lease().into_value())
            .collect())
    }
    fn jim_search_current_elements(
        &self,
        value: &Value,
    ) -> Result<Vec<Value>, tcl_syntax::value::ValueError> {
        let backing = value
            .native_list_backing_in(tcl_syntax::native_string::NativeStringProtocol::Jim084)?
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "Jim lsearch callback changed selected List primary",
            ))?;
        Ok(backing
            .iter()
            .map(|value| value.native_lifetime_lease().into_value())
            .collect())
    }
    fn jim_search_regexp_command(&mut self) -> Value {
        Value::new_native_string_bytes(b"regexp".as_slice()).into_native_unowned_lifetime()
    }
    fn jim_search_group(&mut self, values: Vec<Value>) -> Value {
        Value::native_list_constructor(
            values,
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )
        .into_native_unowned_lifetime()
    }
    fn jim_search_begin(&mut self) -> Value {
        Value::native_list_constructor(
            Vec::new(),
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )
    }
    fn jim_search_append(
        &mut self,
        list: &mut Value,
        values: &[Value],
    ) -> Result<(), tcl_syntax::value::ValueError> {
        list.native_list_append_prepared_elements(
            values,
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )
    }
    fn jim_search_finish(&mut self, result: Value) -> Result<Value, tcl_syntax::value::ValueError> {
        Ok(self.adopt_native_interp_result(result)?.into_value())
    }
    fn jim_search_publish(
        &mut self,
        value: &Value,
    ) -> Result<Value, tcl_syntax::value::ValueError> {
        Ok(self
            .adopt_native_interp_result(value.native_lifetime_lease().into_value())?
            .into_value())
    }
    fn jim_search_current_result(&self) -> Result<Value, tcl_syntax::value::ValueError> {
        self.with_native_interp_result(|value| value.native_lifetime_lease().into_value())
    }
}

/// `lsort ?-option value ...? list` — a thin adapter over the shared
/// [`tcl_cmd_core::lsort`] core, with `-index`/`-stride`/`-indices` and
/// `-command` (the comparator evaluates Tcl through `vm.dispatch`) alongside
/// the comparison modes.
fn cmd_lsort(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    use tcl_cmd_core::index::NativeIndexOps;
    use tcl_cmd_core::lsort::{Lsort, build_command, prepare, sort_command};
    if vm.index_c_version().is_some() || vm.index_jim_sort_selected() {
        let release = vm.runtime_version();
        return match tcl_cmd_core::lsort::run_original(
            vm,
            args,
            release,
            vm_compare_original,
            crate::command::completion_from_cmd_error,
        ) {
            Ok(value) => ok(value),
            Err(completion) => completion,
        };
    }
    let release = vm.runtime_version();
    let mut job = match prepare(vm, args, release) {
        Ok(Lsort::Done(v)) => return ok(v),
        Ok(Lsort::Original(result)) => {
            let (tcl_cmd_core::index::IndexResult::Borrowed(value)
            | tcl_cmd_core::index::IndexResult::Created(value)
            | tcl_cmd_core::index::IndexResult::Detached(value)
            | tcl_cmd_core::index::IndexResult::ReturnedOwnedTransport(value)) = result;
            return ok(value);
        }
        Ok(Lsort::Command(job)) => job,
        Err(error) => {
            if let Some(command_error) = error.command_error {
                return crate::command::completion_from_cmd_error(vm, command_error);
            }

            return match error.native_access_refusal {
                Some(error) => vm.refuse_host_command(error.to_string()),
                None => Completion::new(
                    tcl_runtime_api::Code::Error,
                    Value::from_string_bytes(error.message),
                    Value::empty(),
                ),
            };
        }
    };
    // `-command`: split the comparison prefix into words, run the reentrant merge
    // sort over the VM comparator (no `ValueOps` borrow during the eval), build.
    let prefix = match job.cmd_prefix.as_list() {
        Ok(w) => w,
        Err(e) => return crate::command::completion_from_tcl_error(vm, e),
    };
    if let Err(c) = sort_command(&mut job, |a, b| {
        vm_compare(
            vm,
            &prefix,
            tcl_cmd_core::index::key_value::<Vm>(a),
            tcl_cmd_core::index::key_value::<Vm>(b),
        )
    }) {
        return c;
    }
    ok(build_command(vm, &job))
}

/// Evaluate the actual command List and convert its returned original under
/// Registry's independent comparison-result purpose, retaining the outer scope.
fn vm_compare_original(
    vm: &mut Vm,
    original: &<Vm as tcl_cmd_core::index::NativeIndexOps>::IndexOperation,
    command: &Value,
) -> Result<core::cmp::Ordering, Completion<Value>> {
    use tcl_cmd_core::index::NativeIndexOps;
    let mut invoked: Option<Vec<Value>> = None;
    let mut completion = if vm.index_jim_sort_selected() {
        vm.eval_original_script_value(
            command,
            tcl_native_model::native_eval_object::EvalObjectPurpose::Eval,
            None,
        )
        .map_err(|error| crate::command::completion_from_tcl_error(vm, error))?
    } else {
        let words = vm
            .index_list_elements(command)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
        let Some((name, arguments)) = words.split_first() else {
            return Err(err("invalid command name \"\""));
        };
        invoked = Some(words.clone());
        vm.invoke_command_value_at(
            vm.current_ns_id(),
            name,
            arguments,
            &[],
            tcl_registry::command_lookup::CommandLookupOrigin::Ordinary,
        )
    };
    vm.check_index_operation(original)
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
    if !completion.code.is_ok() {
        if vm.index_c_version().is_some() {
            // The comparator's own trace (its procedure frames) is the
            // interpreter's; a completion without `-errorinfo` keeps it.
            let carries_info = completion.code == tcl_runtime_api::Code::Error
                && crate::command::opt_get_checked(vm, &completion.options, b"-errorinfo")
                    .ok()
                    .flatten()
                    .is_some();
            let trace = vm.error_info_value().map(<[u8]>::to_vec);
            // The comparator ran in an activation of its own, which has
            // retired the options objects it issued; the interpreter already
            // holds that error's code (C restores nothing here), so only a
            // completion whose error code is still live is restored.
            let code = crate::command::opt_get_checked(vm, &completion.options, b"-errorcode")
                .ok()
                .flatten();
            let live = code.as_ref().is_none_or(Value::native_object_is_live);
            let restored = if !live {
                Ok(())
            } else if completion.code == tcl_runtime_api::Code::Error
                && !carries_info
                && trace.is_none()
            {
                // No command has logged this error, so its trace starts below.
                if let Some(code) = code {
                    vm.restore_guest_error_code(code);
                }
                Ok(())
            } else {
                vm.restore_completion_error_state(&completion)
            };
            if (!carries_info || !live)
                && let Some(trace) = trace
            {
                vm.seed_error_info_original(&Value::new_native_string_bytes(&*trace), &trace);
            }
            // C's `Tcl_EvalObjv` logs the comparator command it ran.
            if completion.code == tcl_runtime_api::Code::Error
                && let Some(words) = invoked.as_ref()
            {
                let text = Value::list(words.clone()).string_bytes();
                let message = completion.result.string_bytes();
                vm.clear_error_logged();
                vm.log_command_info(&*text, &*message, 0);
            }
            vm.check_index_operation(original)
                .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
            restored.map_err(|error| crate::command::completion_from_tcl_error(vm, error))?;
            if vm.error_info_value().is_none() {
                let message = original_comparison_string(vm, original, &completion.result)
                    .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
                vm.seed_error_info_original(&completion.result, &message);
            }
            vm.seed_error_info_frame(b"", b"\n    (-compare command)");
            vm.check_index_operation(original)
                .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
            if completion.code == tcl_runtime_api::Code::Error {
                let options = vm.completion_options_snapshot(&completion);
                vm.check_index_operation(original)
                    .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?;
                completion.options = options
                    .map_err(|error| crate::command::completion_from_tcl_error(vm, error))?;
            }
        }
        return Err(completion);
    }
    original_comparison_result(vm, original, &completion.result)
        .map_err(|error| crate::command::completion_from_cmd_error(vm, error))
}

fn original_comparison_string(
    vm: &mut Vm,
    original: &<Vm as tcl_cmd_core::index::NativeIndexOps>::IndexOperation,
    result: &Value,
) -> Result<std::rc::Rc<[u8]>, tcl_cmd_core::CmdError> {
    use crate::interp::native_numeric_ops::OriginalNumericOps;
    let selected = vm.object_materialization().ok_or(
        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "original comparison diagnostic String",
        ),
    )?;
    let numeric = OriginalNumericOps::in_original_scope(vm, original.original_scope())?;
    let reached = numeric.string(result, selected.protocol());
    if let Err(first) = &reached {
        numeric.retain_failure(first);
    }
    numeric.current_for_value(result)?;
    reached
}

fn original_comparison_result(
    vm: &mut Vm,
    original: &<Vm as tcl_cmd_core::index::NativeIndexOps>::IndexOperation,
    result: &Value,
) -> Result<core::cmp::Ordering, tcl_cmd_core::CmdError> {
    use crate::expr::{OriginalNumericCommandContext, original_numeric_command_ops};
    use tcl_cmd_core::CmdError;
    use tcl_native_model::native_numeric_error::NativeNumericCommandPurpose;
    use tcl_syntax::{scalar_getter::NativeScalarGetterValue, value::ValueError};
    let context = OriginalNumericCommandContext {
        original: Some(original.original_scope()),
        authored: vm.authored_numeric_context(),
    };
    if let Some(authored) = context.authored {
        let reached = result.as_int_with_stages(Some(authored));
        context.current(vm)?;
        return reached
            .map(|integer| integer.cmp(&0))
            .map_err(|error| crate::expr::numeric_command_guest_error(vm, context, error));
    }
    original_numeric_command_ops(
        vm,
        context,
        NativeNumericCommandPurpose::ListSortComparisonResult,
        |numeric, selected| {
            let reached = numeric.getter(result, selected.getter_kind());
            if let Err(first) = &reached {
                numeric.retain_failure(first);
            }
            numeric.current_for_value(result)?;
            let reached = reached.map_err(|error| {
                if error.native_execution_refusal().is_some()
                    || error.clone().into_byte_details().primitive_getter.is_none()
                {
                    return error;
                }
                selected.comparison_result_error().map_or(error, |wrapper| {
                    CmdError::with_error_code_bytes(wrapper.message, wrapper.error_code)
                })
            })?;
            let NativeScalarGetterValue::Wide(integer) = reached else {
                return Err(ValueError::ScalarNumericInputUnavailable.into());
            };
            Ok(integer.cmp(&0))
        },
    )
}

/// The `lsort -command` comparator: invoke `<prefix words...> a b` and read its
/// integer result as a sign. Uses `vm.dispatch` (argv-based — no re-parsing, so
/// elements containing `$`/`[` are passed literally).
fn vm_compare(
    vm: &mut Vm,
    prefix: &[Value],
    a: &Value,
    b: &Value,
) -> Result<i32, Completion<Value>> {
    use tcl_runtime_api::Commands;
    let Some((name, pre_args)) = prefix.split_first() else {
        return Err(err("-command comparison command is empty"));
    };
    let mut argv: Vec<Value> = pre_args.to_vec();
    argv.push(a.clone());
    argv.push(b.clone());
    let comp = match vm.dispatch(&name.to_str(), &argv) {
        Ok(completion) => completion,
        Err(first) => {
            return Err(vm.refuse_tcl_host_failure(crate::error::TclHostFailure::Execution(first)));
        }
    };
    if !comp.code.is_ok() {
        if comp.code == tcl_runtime_api::Code::Error {
            let mut words = vec![name.clone()];
            words.extend(argv);
            let message = comp.result.to_str();
            // C's `Tcl_EvalObjv` logs the comparator command it ran.
            vm.log_command_info(
                Value::list(words).to_str().as_bytes(),
                message.as_bytes(),
                0,
            );
            vm.seed_error_info_frame(message.as_bytes(), "\n    (-compare command)");
        }
        return Err(comp);
    }
    // C reads the comparator's result as a C `int`.
    match comp.result.as_c_int() {
        Ok(order) => Ok(order.signum()),
        Err(_) => Err(err_with_code(
            "-compare command returned non-integer result",
            "TCL OPERATION LSORT COMPARISONFAILED",
        )),
    }
}

fn cmd_concat(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    adapt(vm, |vm| list_core::concat_selected(vm, args))
}

fn cmd_join(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [l] => adapt(vm, |vm| list_core::join(vm, l, None)),
        [l, s] => adapt(vm, |vm| list_core::join(vm, l, Some(s))),
        _ => err_wrong_args(vm, "join list ?joinString?"),
    }
}

fn cmd_split(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [s] => adapt(vm, |vm| list_core::split(vm, s, None)),
        [s, c] => adapt(vm, |vm| list_core::split(vm, s, Some(c))),
        _ => err_wrong_args(vm, "split string ?splitChars?"),
    }
}
