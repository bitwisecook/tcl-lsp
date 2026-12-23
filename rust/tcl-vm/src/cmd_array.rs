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

//! The `array` ensemble builtin — a thin adapter over the shared
//! [`tcl_cmd_core::array`] core. The read-side (`exists`/`size`/`names`/`get`) and
//! `unset` are shared over the VM's `VarStore`/`Frames`/`ValueOps`; `set` (whose
//! per-element write traces must fail the command) stays here. An unshared
//! `array unset a` (no pattern) that iterates and unsets elements would leave
//! an empty array instead of removing the whole array.

use tcl_cmd_core::array::{self, search};
use tcl_cmd_core::{CmdError, VarMiss};
use tcl_registry::{ArgRole, InvocationWord, InvocationWords};
use tcl_runtime_api::completion_options::{
    self as shared_options, ControlOptionPolicy, OptionValue,
};
use tcl_runtime_api::{ArrayTarget, Code, Completion, VarStore};

use crate::command::{completion_from_tcl_error, settle_control_options};
use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("array", cmd_array);
    // Ensemble member commands the codegen rewrites `array <sub>` into.
    vm.register("::tcl::array::exists", |vm, a| member_op(vm, "exists", a));
    vm.register("::tcl::array::names", |vm, a| member_op(vm, "names", a));
    vm.register("::tcl::array::get", |vm, a| member_op(vm, "get", a));
    vm.register("::tcl::array::set", |vm, a| member_op(vm, "set", a));
    vm.register("::tcl::array::size", |vm, a| member_op(vm, "size", a));
    vm.register("::tcl::array::unset", |vm, a| member_op(vm, "unset", a));
    vm.register("::tcl::array::for", |vm, a| member_op(vm, "for", a));
    vm.register("::tcl::array::default", |vm, a| member_op(vm, "default", a));
    vm.register("::tcl::array::anymore", |vm, a| member_op(vm, "anymore", a));
    vm.register("::tcl::array::donesearch", |vm, a| {
        member_op(vm, "donesearch", a)
    });
    vm.register("::tcl::array::nextelement", |vm, a| {
        member_op(vm, "nextelement", a)
    });
    vm.register("::tcl::array::startsearch", |vm, a| {
        member_op(vm, "startsearch", a)
    });
    vm.register("::tcl::array::statistics", |vm, a| {
        member_op(vm, "statistics", a)
    });
}

/// `array`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it.
const ARRAY_SUBS: &[&str] = &[
    "anymore",
    "default",
    "donesearch",
    "exists",
    "for",
    "get",
    "names",
    "nextelement",
    "set",
    "size",
    "startsearch",
    "statistics",
    "unset",
];

/// `array option arrayName ?arg ...?` — dispatch to the subcommand handler.
fn cmd_array(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    // `for` and `default` only take part in prefix matching from Tcl 9.
    let subs = crate::environment::release_subcommands(
        vm.command_surface_profile(),
        release,
        "array",
        ARRAY_SUBS,
    );
    let invoked = |vm: &Vm| vm.invoked_usage(args).unwrap_or_else(|| "array".to_owned());
    let word = args.first().map(Value::to_str);
    let word = word.as_deref().map(str::as_bytes);
    // Only an error needs the spelling, so look again with it on a miss.
    let Ok(index) = array::resolve_member(subs, "array", word, args.len(), release) else {
        let error = array::resolve_member(subs, &invoked(vm), word, args.len(), release)
            .expect_err("the spelling does not change the lookup");
        return vm.cmd_error(error);
    };
    let sub = subs[index];
    let rest = &args[1..];
    let misuse = misuse(vm, sub, rest, |vm| format!("{} {sub}", invoked(vm)));
    array_op(vm, sub, rest, misuse)
}

/// A separately invocable member command, such as `::tcl::array::set`.
fn member_op(vm: &mut Vm, sub: &'static str, args: &[Value]) -> Completion<Value> {
    let misuse = misuse(vm, sub, args, |vm| {
        vm.invoked_usage(args)
            .unwrap_or_else(|| format!("::tcl::array::{sub}"))
    });
    array_op(vm, sub, args, misuse)
}

/// The argument-count error `sub` ends in, worded before a trace callback can
/// replace the recorded spelling. `array default` also checks its option's
/// own count, after the trace.
fn misuse(
    vm: &Vm,
    sub: &str,
    rest: &[Value],
    invoked: impl FnOnce(&Vm) -> String,
) -> Option<CmdError> {
    let operands = array::arity_error(sub, rest.len(), vm.runtime_version()).or_else(|| {
        let option = (sub == "default").then(|| rest[0].to_str())?;
        let option = array::default_option(option.as_bytes()).ok()?;
        array::default_arity_error(option, rest.len() - 2)
    })?;
    Some(array::wrong_args(&invoked(vm), operands))
}

fn array_op(vm: &mut Vm, sub: &str, rest: &[Value], misuse: Option<CmdError>) -> Completion<Value> {
    if sub == "default" {
        return array_default(vm, rest, misuse);
    }
    let traced_first = array::traces_before_arity(vm.runtime_version());
    if !traced_first && let Some(error) = misuse {
        return vm.cmd_error(error);
    }
    // A release that compiles this `array set` makes the array before it reads
    // the list. The command holds no script of the procedure body.
    let compiled = sub == "set" && vm.pending.release_compiled.take().is_some();
    if compiled {
        vm.pending.procedure_body.dispatch = false;
    }
    // `LocateArray` is the one semantic entry for every array subcommand,
    // including the compiler-lowered `::tcl::array::*` commands above. Derive
    // the target from the dialect-selected registry member: it is the unique
    // VarRead/VarWrite argument, not a second command-name/index table.
    let trace_target = if traced_first {
        rest.first().map(|name| name.to_str().to_string())
    } else {
        array_trace_target(vm, sub, rest)
    };
    if sub == "for" {
        return array_for(vm, rest, trace_target.as_deref());
    }
    if let Some(name) = trace_target {
        return vm.with_array_trace_target(&name, |vm, target| match misuse {
            Some(error) => vm.cmd_error(error),
            None => array_op_after_trace(vm, sub, rest, Some(target), compiled),
        });
    }
    match misuse {
        Some(error) => vm.cmd_error(error),
        None => array_op_after_trace(vm, sub, rest, None, compiled),
    }
}

/// TIP 508 validates the outer arity and option before `LocateArray`, then
/// checks the option's own arity after any array trace has run.
fn array_default(vm: &mut Vm, args: &[Value], misuse: Option<CmdError>) -> Completion<Value> {
    let (word, name, value) = match args {
        [word, name] => (word, name, None),
        [word, name, value] => (word, name, Some(value)),
        _ => return vm.cmd_error(misuse.expect("the outer count is wrong")),
    };
    let word = word.to_str();
    let option = match array::default_option(word.as_bytes()) {
        Ok(option) => option,
        Err(error) => return vm.cmd_error(error),
    };
    let name = name.to_str();
    vm.with_array_trace_target(&name, |vm, target| {
        if let Some(error) = misuse {
            return vm.cmd_error(error);
        }
        let not_array =
            || crate::command::lookup_error(format!("\"{name}\" isn't an array"), "ARRAY", &name);
        match (option, value) {
            ("set", Some(value)) => vm
                .set_array_default(&name, value.clone())
                .map_or_else(|error| error, |()| ok(Value::empty())),
            ("get", None) => match vm.array_default_at(target) {
                Ok(Some(value)) => ok(value),
                Ok(None) => vm.cmd_error(CmdError::with_error_code(
                    "array has no default value",
                    "TCL READ ARRAY DEFAULT",
                )),
                Err(_) => not_array(),
            },
            ("exists", None) => match vm.array_default_at(target) {
                Ok(value) => ok(Value::bool(value.is_some())),
                Err(VarMiss::NotArray) => not_array(),
                Err(_) => ok(Value::bool(false)),
            },
            ("unset", None) => {
                if let Err(error) = vm.confine_store(&name, vm.current_level()) {
                    return error;
                }
                if matches!(vm.array_default_at(target), Err(VarMiss::NotArray)) {
                    return not_array();
                }
                vm.unset_array_default_at(target);
                ok(Value::empty())
            }
            _ => unreachable!("the option and its count were checked"),
        }
    })
}

fn array_op_after_trace(
    vm: &mut Vm,
    sub: &str,
    rest: &[Value],
    target: Option<&ArrayTarget>,
    compiled: bool,
) -> Completion<Value> {
    if let Some(result) = search::dispatch(vm, sub, rest, target, vm.runtime_version()) {
        return result.map_or_else(|error| vm.cmd_error(error), ok);
    }
    // The read-side + `unset` live in the shared core.
    if let Some(result) = array::dispatch_at::<_, _, crate::cmd_regexp::CrateEngine>(
        vm,
        sub,
        rest,
        target,
        vm.runtime_version(),
    ) {
        return match result {
            Ok(result) => {
                let Some(miss) = result.read_miss else {
                    return ok(result.value);
                };
                let carried = shared_options::retained_array_read_options(&miss, |bytes| {
                    Value::string(String::from_utf8_lossy(bytes))
                });
                let rows = shared_options::plan(vm.runtime_version(), Code::Ok, 0, &carried, None);
                let options = Value::list(
                    rows.into_iter()
                        .flat_map(|(key, value)| {
                            let value = match value {
                                OptionValue::Integer(value) => Value::int(value),
                                OptionValue::Value(value) => value,
                            };
                            [Value::string(String::from_utf8_lossy(&key)), value]
                        })
                        .collect(),
                );
                Completion::new(Code::Ok, result.value, options)
            }
            Err(e) => vm.cmd_error(e),
        };
    }
    // Per-runtime: `array set` (its per-element write traces must fail the
    // command), `array for` (iterates a body), and the unknown-subcommand message.
    match sub {
        "set" => match rest {
            [n, list] => {
                // C's `Tcl_ArrayObjCmd` set path resolves the target through
                // the standard variable lookup *before* it looks at the list,
                // and that lookup parses the name: an element-form name yields
                // a scalar element cell, never an array, so the command refuses
                // it. The check therefore precedes both the list
                // parse and the even-length test.
                //
                // Oracle, identical on tclsh 8.4.20 / 8.5.19 / 8.6.14 / 9.0.4 /
                // 9.1 (`catch` result : message):
                //
                //   array set (x) {a 1}     -> 1:can't set "(x)": variable isn't array
                //   array set (x) {}        -> 1:can't set "(x)": variable isn't array
                //   array set (x) {a}       -> 1:can't set "(x)": variable isn't array
                //   array set (x) "a \{b"   -> 1:can't set "(x)": variable isn't array
                //   array set arr(k) {a 1}  -> 1:can't set "arr(k)": variable isn't array
                //   array set {arr(k)} {a 1}-> 1:can't set "arr(k)": variable isn't array
                //   array set okarr {a}     -> 1:list must have an even number of elements
                //   array set {a)b} {a 1}   -> 0:            (a `)` with no `(` is a name)
                //   array set {a(b} {a 1}   -> 0:            (an unclosed `(` is a name)
                //
                // 8.6+ also carry `errorCode` `TCL LOOKUP VARNAME <name>`, the
                // whole name as written (8.4 / 8.5: `NONE`).
                let name = n.to_str();
                if !vm.parent_namespace_exists(&name) {
                    let linked = compiled && !list.to_str().is_empty();
                    return vm.cmd_error(array::set_namespace_error(&name, linked));
                }
                if tcl_syntax::naming::split_element_ref(&name).is_some() {
                    return vm.cmd_error(tcl_cmd_core::CmdError::variable(
                        tcl_cmd_core::VarOp::Set,
                        &name,
                        None,
                        tcl_cmd_core::VarMiss::NotArray,
                        tcl_cmd_core::VarLookup::Name,
                    ));
                }
                if compiled && let Err(e) = make_array(vm, &name) {
                    return e;
                }
                let items = match list.as_list() {
                    Ok(i) => i,
                    Err(e) => return completion_from_tcl_error(e),
                };
                if items.len() % 2 != 0 {
                    return vm.cmd_error(tcl_cmd_core::CmdError::argument_format(
                        "list must have an even number of elements",
                    ));
                }
                if items.is_empty() {
                    // `array set a {}` still materialises an empty array; onto an
                    // existing scalar it errors. C words *this* case as the
                    // command (`can't array set "a"`), distinct from the
                    // per-element `set` message taken on a non-empty list.
                    if let Err(e) = make_array(vm, &name) {
                        return e;
                    }
                } else {
                    // Write element by element so a scalar target fails at the
                    // *element* write — naming `a(key)`, as C's `TclArraySet`
                    // does — rather than pre-checked under the bare name.
                    let mut i = 0;
                    while i + 1 < items.len() {
                        if let Err(e) =
                            vm.set_array_elem(&name, &items[i].to_str(), items[i + 1].clone())
                        {
                            return e;
                        }
                        i += 2;
                    }
                }
                ok(Value::empty())
            }
            _ => unreachable!("the count was checked"),
        },
        // Unreachable from `cmd_array` (every `ARRAY_SUBS` name is handled
        // above or by the shared core); the registered `::tcl::array::*`
        // entry points pass canonical names.
        other => err(
            String::from_utf8_lossy(&tcl_cmd_core::ensemble::unknown_subcommand_message(
                ARRAY_SUBS,
                other.as_bytes(),
                true,
                b"::tcl::array",
            ))
            .into_owned(),
        ),
    }
}

fn array_trace_target(vm: &Vm, sub: &str, rest: &[Value]) -> Option<String> {
    let profile = vm.command_surface_profile();
    let registry = crate::environment::store_for_profile(profile);
    let words: Vec<InvocationWord<'_>> = std::iter::once(InvocationWord::Literal(sub))
        .chain(rest.iter().map(|_| InvocationWord::Dynamic))
        .collect();
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal("array"), &words),
            Some(crate::environment::surface_point(profile)),
        )
        .resolved()?;
    if resolved.subcommand.resolved()?.canonical_name != sub {
        return None;
    }
    let facts = resolved.facts();
    let index = facts
        .sole_argument_index_for_roles(words.len(), &[ArgRole::VarRead, ArgRole::VarWrite])?
        .checked_sub(1)?;
    rest.get(index).map(|value| value.to_str().to_string())
}

/// Make `name` an array. Confined stores refuse one outside the activation
/// before it is made.
fn make_array(vm: &mut Vm, name: &str) -> Result<(), Completion<Value>> {
    vm.confine_store(name, vm.current_level())?;
    vm.ensure_array(name)
}

/// `array for {keyVar valueVar} arrayName script` — iterate the array's elements,
/// binding the two vars and running the body once per pair (mirrors `dict for`;
/// `break`/`continue` apply, an error/return propagates). The element set is
/// snapshotted up front so body mutations don't perturb the walk.
fn array_for(vm: &mut Vm, rest: &[Value], trace_target: Option<&str>) -> Completion<Value> {
    let [vars, arrname, body] = rest else {
        unreachable!("the count was checked");
    };
    let vnames = match vars.as_list() {
        Ok(v) => v,
        Err(e) => return completion_from_tcl_error(e),
    };
    let [kvar, vvar] = vnames.as_slice() else {
        return err("must have two variable names");
    };
    let kvar = kvar.to_str().to_string();
    let vvar = vvar.to_str().to_string();
    let name = arrname.to_str().to_string();
    let body = body.to_str().to_string();
    // C validates the loop-variable list before `LocateArray`; all later
    // validation happens after the array operation trace.
    if let Some(located_name) = trace_target {
        return vm.with_array_trace_target(located_name, |vm, target| {
            array_for_after_trace(vm, &kvar, &vvar, &name, &body, target)
        });
    }
    let target = VarStore::array_target(vm, tcl_runtime_api::Frames::current(vm), &name);
    array_for_after_trace(vm, &kvar, &vvar, &name, &body, &target)
}

fn array_for_after_trace(
    vm: &mut Vm,
    kvar: &str,
    vvar: &str,
    name: &str,
    body: &str,
    target: &ArrayTarget,
) -> Completion<Value> {
    let Some(keys) = VarStore::array_search_keys_at(vm, target) else {
        return crate::command::lookup_error(format!("\"{name}\" isn't an array"), "ARRAY", name);
    };
    let revision = VarStore::array_revision_at(vm, target);
    // Snapshot the physical hash keys, including undefined shells created by a
    // trace or link. C skips a candidate only when the iterator reaches it, so
    // defining an existing shell during an earlier body makes it a later row;
    // insertion/removal and unsetting a value invalidate the search revision.
    for k in &keys {
        if !same_array_target(vm, name, target, revision) {
            return array_for_changed();
        }
        if !VarStore::array_elem_exists_at(vm, target, k) {
            continue;
        }
        let value = vm.read_elem_swallowing_trace_error(name, k);
        // The read trace runs before Tcl assigns either loop variable. If it
        // deletes this element, the key is still assigned, the value variable
        // retains its previous value, and the body runs once; the structural
        // revision is diagnosed after that body unless it breaks the search.
        if let Err(e) = vm.set_var(kvar, Value::string(k.clone())) {
            return e;
        }
        if let Some(value) = value
            && let Err(e) = vm.set_var(vvar, value)
        {
            return e;
        }
        match vm.eval_source(body) {
            Ok(c) => match c.code {
                Code::Ok | Code::Continue => {}
                Code::Break => break,
                _ => return c,
            },
            Err(e) => return err(e.message),
        }
        // The body may have added/removed elements (a structural change), which
        // invalidates the enumeration — abort as C does.
        if !same_array_target(vm, name, target, revision) {
            return array_for_changed();
        }
    }
    settle_control_options(ok(Value::empty()), ControlOptionPolicy::FRESH_SETTLED)
}

fn same_array_target(vm: &Vm, name: &str, original: &ArrayTarget, revision: Option<u64>) -> bool {
    let current = VarStore::array_target(vm, tcl_runtime_api::Frames::current(vm), name);
    current.cell_id() == original.cell_id()
        && VarStore::array_keys_at(vm, original).is_some()
        && revision
            .is_none_or(|expected| VarStore::array_revision_at(vm, original) == Some(expected))
}

fn array_for_changed() -> Completion<Value> {
    crate::command::err_with_code("array changed during iteration", "TCL READ array for")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_array_unset_preserves_constant_error_identity() {
        let mut vm = Vm::new();
        vm.ensure_array("a").expect("array");
        vm.mark_constant("a");

        let completion = array_op_after_trace(&mut vm, "unset", &[Value::string("a")], None, false);

        assert_eq!(completion.code, Code::Error);
        assert_eq!(
            completion.result.to_str().as_ref(),
            r#"can't unset "a": variable is a constant"#
        );
        assert_eq!(
            crate::command::resolved_error_code(&completion, vm.runtime_version())
                .to_str()
                .as_ref(),
            "TCL UNSET CONST"
        );
        assert!(VarStore::array_keys(&vm, tcl_runtime_api::Frames::current(&vm), "a").is_some());
    }
}
