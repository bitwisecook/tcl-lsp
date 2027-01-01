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

//! The `dict` ensemble over the VM's typed dictionary representation.

use std::rc::Rc;

use tcl_cmd_core::ensemble::EnsembleToken;
use tcl_runtime_api::completion_options::ControlOptionPolicy;
use tcl_runtime_api::{Code, Completion, FatalTail};

use crate::cmd_frames::ScriptFrame;
use crate::command::{BuiltinFn, EnsembleDef, settle_control_options};
use crate::compiled::CompiledUnit;
use crate::error::TclError;
use crate::exec::{EachLoopGroup, EachLoopMode, EachLoopReq};
use crate::interp::{Vm, err, ok};
use crate::value::{DictPathError, Value};

pub(crate) fn register(vm: &mut Vm) {
    // Ensemble member commands the codegen rewrites `dict <sub>` into, each
    // under the rooted spelling the registry names it by.
    let mut member = |name: &'static str, handler: BuiltinFn| vm.register_spelled(name, handler);
    member("::tcl::dict::create", |vm, a| member_op(vm, "create", a));
    member("::tcl::dict::get", |vm, a| member_op(vm, "get", a));
    member("::tcl::dict::exists", |vm, a| member_op(vm, "exists", a));
    member("::tcl::dict::keys", |vm, a| member_op(vm, "keys", a));
    member("::tcl::dict::values", |vm, a| member_op(vm, "values", a));
    member("::tcl::dict::size", |vm, a| member_op(vm, "size", a));
    member("::tcl::dict::merge", |vm, a| member_op(vm, "merge", a));
    member("::tcl::dict::set", |vm, a| member_op(vm, "set", a));
    member("::tcl::dict::unset", |vm, a| member_op(vm, "unset", a));
    member("::tcl::dict::for", |vm, a| member_op(vm, "for", a));
    member("::tcl::dict::map", |vm, a| member_op(vm, "map", a));
    member("::tcl::dict::incr", |vm, a| member_op(vm, "incr", a));
    member("::tcl::dict::info", |vm, a| member_op(vm, "info", a));
    member("::tcl::dict::append", |vm, a| member_op(vm, "append", a));
    member("::tcl::dict::lappend", |vm, a| member_op(vm, "lappend", a));
    member("::tcl::dict::filter", |vm, a| member_op(vm, "filter", a));
    member("::tcl::dict::getdef", |vm, a| member_op(vm, "getdef", a));
    member("::tcl::dict::getwithdefault", |vm, a| {
        member_op(vm, "getwithdefault", a)
    });
    member("::tcl::dict::remove", |vm, a| member_op(vm, "remove", a));
    member("::tcl::dict::replace", |vm, a| member_op(vm, "replace", a));
    member("::tcl::dict::update", |vm, a| member_op(vm, "update", a));
    member("::tcl::dict::with", |vm, a| member_op(vm, "with", a));

    let namespace = vm
        .namespace_token_for_written("::tcl::dict")
        .expect("the dict member commands opened their namespace");
    let def = EnsembleDef {
        namespace,
        map: Vec::new(),
        subcommands: None,
        prefixes: true,
        parameters: Vec::new(),
        unknown: None,
    };
    let token = Rc::new(EnsembleToken::new_shipped(
        def,
        "::dict".to_owned(),
        "dict",
        crate::cmd_ensemble::set_shipped_map,
    ));
    vm.register_namespace_ensemble("dict", &token);
}

type StringPairs = Vec<(String, Value)>;

/// Dispatch a separately invocable ensemble implementation command. Its arity
/// text uses the actual command spelling, including a name installed by
/// `rename`, rather than reconstructing `dict <subcommand>`.
fn member_op(vm: &mut Vm, sub: &str, args: &[Value]) -> Completion<Value> {
    let invoked = vm
        .invoked_name()
        .map_or_else(|| format!("::tcl::dict::{sub}"), str::to_owned);
    dict_op(vm, sub, args, &invoked)
}

/// The dictionary's `(key-string, value)` pairs in insertion order, each key
/// once with its last value, as `SetDictFromAny` reads them.
pub(crate) fn pairs(v: &Value) -> Result<StringPairs, Completion<Value>> {
    let pairs = v.dict_pairs().map_err(|error| unreadable(&error))?;
    let text = |(key, value): (Value, Value)| (key.to_str().to_string(), value);
    Ok(pairs.into_iter().map(text).collect())
}

/// `dict incr`'s step: an existing value goes through `TclIncrObj`, while a
/// new key only checks the increment is an integer of any size
/// (`Tcl_GetBignumFromObj`), so a new key's `1.5` is `TCL VALUE NUMBER`.
pub(crate) fn dict_incr(old: Option<&Value>, inc: &Value) -> Result<Value, Completion<Value>> {
    let refused = |error: tcl_syntax::value::ValueError| {
        crate::command::completion_from_cmd_error(error.into())
    };
    if old.is_none() && crate::expr::value_as_bigint(inc).is_none() {
        let error = match inc.as_int() {
            Err(e) if e.error_code.as_deref() == Some("TCL VALUE INTEGER") => {
                tcl_syntax::value::ValueError::DoubleNotInteger(inc.to_str().to_string())
            }
            _ => tcl_syntax::value::ValueError::NotInteger(inc.to_str().to_string()),
        };
        return Err(refused(error));
    }
    crate::value_ops::int_add(old, inc).map_err(refused)
}

fn refused(vm: &mut Vm, error: DictPathError) -> Completion<Value> {
    match error {
        DictPathError::Parse(error) => unreadable(&error),
        DictPathError::Missing(key) => {
            vm.cmd_error(tcl_cmd_core::dict::key_not_known(&key.to_unicode()))
        }
    }
}

fn unreadable(error: &TclError) -> Completion<Value> {
    crate::exec::dict_parse_err(&error.message)
}

/// Change the dictionary in the variable `name`, which starts empty, and give
/// the result. `change` gets the value and the number of handles on it that
/// are the runtime's own.
fn change_variable(
    vm: &mut Vm,
    name: &str,
    change: impl FnOnce(&mut Value, usize) -> Result<(), DictPathError>,
) -> Result<Value, Completion<Value>> {
    if let Some(held) = vm.held_value(name, None) {
        let changed = change(held, 1).map(|()| held.clone());
        return changed.map_err(|error| refused(vm, error));
    }
    let mut dict = vm.read_for_update(name).unwrap_or_else(Value::empty);
    change(&mut dict, 2).map_err(|error| refused(vm, error))?;
    vm.store_var_result(name, dict)
}

/// Change the value of `key` in the dictionary in the variable `name`: `read`
/// sees the old value, if any, and `write` stores what it gives.
fn change_key<T>(
    vm: &mut Vm,
    name: &str,
    key: &Value,
    read: impl FnOnce(&mut Vm, Option<Value>) -> Result<T, Completion<Value>>,
    write: impl FnOnce(&mut Value, usize, T) -> Result<(), TclError>,
) -> Result<Value, Completion<Value>> {
    let held = vm.held_value(name, None).map(|held| held.clone());
    let is_held = held.is_some();
    let mut dict = held
        .or_else(|| vm.read_for_update(name))
        .unwrap_or_else(Value::empty);
    let old = dict
        .dict_lookup(&key.to_text())
        .map_err(|error| unreadable(&error))?;
    let new = read(vm, old)?;
    if is_held {
        drop(dict);
        return change_variable(vm, name, |dict, handles| {
            write(dict, handles, new).map_err(DictPathError::Parse)
        });
    }
    write(&mut dict, 2, new).map_err(|error| unreadable(&error))?;
    vm.store_var_result(name, dict)
}

/// Replace the value of `key` by what `f` makes of it.
pub(crate) fn update_key(
    vm: &mut Vm,
    name: &str,
    key: &Value,
    f: impl FnOnce(&mut Vm, Option<Value>) -> Result<Value, Completion<Value>>,
) -> Result<Value, Completion<Value>> {
    change_key(vm, name, key, f, |dict, handles, new| {
        dict.dict_put(std::slice::from_ref(key), new, handles)
    })
}

/// `dict append`: append the strings `items` to the value of `key`. Without
/// any, the dictionary keeps its text from 9.0.
pub(crate) fn append_to_key(
    vm: &mut Vm,
    name: &str,
    key: &Value,
    items: &[Value],
) -> Result<Value, Completion<Value>> {
    let read = |vm: &mut Vm, old: Option<Value>| {
        let unchanged = old.is_some()
            && items.is_empty()
            && vm.runtime_version() >= tcl_dialect::TclVersion::V9_0;
        Ok((!unchanged).then(|| tcl_cmd_core::var::append_bytes(vm, old, items)))
    };
    change_key(vm, name, key, read, |dict, handles, new| match new {
        Some(new) => dict.dict_put(std::slice::from_ref(key), new, handles),
        None => Ok(()),
    })
}

/// `dict lappend`: append `items` to the list at `key`.
pub(crate) fn extend_key(
    vm: &mut Vm,
    name: &str,
    key: &Value,
    items: &[Value],
) -> Result<Value, Completion<Value>> {
    change_key(
        vm,
        name,
        key,
        |_, old| match old.map(|old| old.as_list().map(drop)) {
            Some(Err(error)) => Err(crate::command::completion_from_tcl_error(error)),
            Some(Ok(())) | None => Ok(()),
        },
        |dict, handles, ()| dict.dict_extend_list(key, items, handles),
    )
}

/// `dict set`: set the value at the path `keys`, and create the dictionaries
/// that are missing on it.
pub(crate) fn set_path(
    vm: &mut Vm,
    name: &str,
    keys: &[Value],
    value: Value,
) -> Result<Value, Completion<Value>> {
    change_variable(vm, name, |dict, handles| {
        dict.dict_put(keys, value, handles)
            .map_err(DictPathError::Parse)
    })
}

/// `dict unset`: remove the last of `keys`, there or not. A missing key before
/// it is C's `key "…" not known in dictionary` (`TclTraceDictPath`).
pub(crate) fn unset_path(
    vm: &mut Vm,
    name: &str,
    keys: &[Value],
) -> Result<Value, Completion<Value>> {
    let (last, path) = keys.split_last().expect("the caller checked the arity");
    change_variable(vm, name, |dict, handles| {
        dict.dict_change(path, handles, |dict| dict.remove(&last.to_text()))
    })
}

/// Follow the nested `keys` path into dict `cur`, returning the value at the
/// leaf (`cur` itself when `keys` is empty). Errors if a key is absent or an
/// intermediate value is not a dict (`dict get` / `dict with` path semantics).
fn get_path(vm: &mut Vm, cur: &Value, keys: &[Value]) -> Result<Value, Completion<Value>> {
    let mut v = cur.clone();
    for key in keys {
        let key = key.to_text();
        v = v
            .dict_lookup(&key)
            .map_err(|error| unreadable(&error))?
            .ok_or_else(|| refused(vm, DictPathError::Missing(key)))?;
    }
    Ok(v)
}

#[allow(clippy::too_many_lines)] // One subcommand-dispatch match; splitting obscures it.
fn dict_op(vm: &mut Vm, sub: &str, rest: &[Value], invoked: &str) -> Completion<Value> {
    // Pure dict subcommands live in the shared command core; the VM is a thin
    // adapter. Only the variable-*mutating* subcommands fall through to the
    // arms below.
    //
    // `dispatch_canon` answers `Some` unconditionally for the pure subcommands,
    // including `info`, so any VM-local arm for those would be unreachable —
    // and not merely inert: a `create` arm built with a plain `Value::list` of
    // the arguments would re-introduce the duplicate-key bug these
    // subcommands must avoid, so no such arm exists here.
    let release = vm.runtime_version();
    if let Some(result) = tcl_cmd_core::dict::dispatch_canon(vm, invoked, sub, rest, release) {
        return match result {
            Ok(v) => ok(v),
            // A *value-parse* failure is re-worded to C's dict spelling and
            // given its `TCL VALUE DICTIONARY …` code; anything else (wrong #
            // args, unknown key) passes through unchanged.
            Err(e) if e.error_code().is_some() => vm.cmd_error(e),
            Err(e) => crate::exec::dict_parse_err(&e.into_message()),
        };
    }
    match sub {
        "set" => {
            // dict set dictVarName key ?key ...? value
            let [varname, keys @ .., value] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?key ...? value");
            };
            if keys.is_empty() {
                return mutation_wrong_args(vm, invoked, "key ?key ...? value");
            }
            settled(set_path(vm, &varname.to_str(), keys, value.clone()))
        }
        "unset" => {
            let [varname, keys @ ..] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?key ...?");
            };
            if keys.is_empty() {
                return mutation_wrong_args(vm, invoked, "key ?key ...?");
            }
            settled(unset_path(vm, &varname.to_str(), keys))
        }
        "incr" => {
            let [varname, key, amt @ ..] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?increment?");
            };
            if amt.len() > 1 {
                return mutation_wrong_args(vm, invoked, "key ?increment?");
            }
            // The same tower addition `incr` uses (`value_ops::int_add`): a sum
            // past `i64` promotes to `i128` and past that to an
            // arbitrary-precision bignum, matching tclsh ( —
            // `dict incr` at `i64::MAX` yields `9223372036854775808`, never an
            // overflow error).
            let one = Value::int(1);
            let inc = amt.first().unwrap_or(&one);
            let mut refused_increment = false;
            let updated = settled(update_key(vm, &varname.to_str(), key, |_, old| {
                let old = old.as_ref();
                refused_increment = old.is_some()
                    && crate::value_ops::incr_refused_operand(old, inc)
                        .is_some_and(|(_, increment)| increment);
                dict_incr(old, inc)
            }));
            if refused_increment {
                vm.with_error_info_frame(updated, "\n    (reading increment)")
            } else {
                updated
            }
        }
        "append" => {
            let [varname, key, strs @ ..] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?value ...?");
            };
            settled(append_to_key(vm, &varname.to_str(), key, strs))
        }
        "lappend" => {
            let [varname, key, vals @ ..] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?value ...?");
            };
            settled(extend_key(vm, &varname.to_str(), key, vals))
        }
        "for" => cmd_dict_for(vm, rest, invoked),
        "map" => cmd_dict_map(vm, rest, invoked),
        "update" => cmd_dict_update(vm, rest, invoked),
        "filter" => cmd_dict_filter(vm, rest, invoked),
        "with" => cmd_dict_with(vm, rest, invoked),
        _ => unreachable!("registered dict implementation {sub}"),
    }
}

fn settled(result: Result<Value, Completion<Value>>) -> Completion<Value> {
    result.map_or_else(|refused| refused, ok)
}

fn dict_wrong_args(invoked: &str, suffix: &str) -> Completion<Value> {
    err(format!("wrong # args: should be \"{invoked} {suffix}\""))
}

fn mutation_wrong_args(vm: &Vm, invoked: &str, operands: &str) -> Completion<Value> {
    let usage = tcl_cmd_core::dict::mutation_usage(vm.runtime_version(), operands);
    dict_wrong_args(invoked, &usage)
}

/// The value of the variable `name`, its read traces run.
fn read_dict_variable(vm: &mut Vm, name: &str) -> Result<Value, Completion<Value>> {
    let read = vm.read_var_traced(name)?;
    read.ok_or_else(|| vm.read_miss(name))
}

/// Store each `(key, variable)` of `bindings` in the dictionary at `path` of
/// the variable `name`, however the body of a `dict with` or `dict update`
/// ended: a key whose variable is unset is removed. A dictionary variable the
/// body unset, or a path it removed, stays that way; a value that is no longer
/// a dictionary is an error, which replaces the body's outcome.
///
/// `snapshot` is the dictionary the compiled `dict with` still holds, which
/// counts as two handles of its own when the variable still has that object.
///
/// Where nothing is stored or removed, the variable keeps its text unless
/// `rewrites` says that the command makes a new one all the same.
pub(crate) fn write_back(
    vm: &mut Vm,
    name: &str,
    path: &[Value],
    bindings: &[(String, String)],
    snapshot: Option<&Value>,
    rewrites: bool,
) -> Result<(), Completion<Value>> {
    let is_held = vm.held_value(name, None).is_some();
    let Some(mut root) = vm.read_for_update(name) else {
        return Ok(());
    };
    let snapshots = if snapshot.is_some_and(|snapshot| root.is_same_object(snapshot)) {
        2
    } else {
        0
    };
    let mut node = root.clone();
    for key in path {
        let next = node.dict_lookup(&key.to_text());
        let Some(next) = next.map_err(|error| unreadable(&error))? else {
            return Ok(());
        };
        node = next;
    }
    node.dict_len().map_err(|error| unreadable(&error))?;
    let values: Vec<_> = bindings
        .iter()
        .map(|(key, var)| (Value::string(key.as_str()), vm.read_for_update(var)))
        .collect();
    let unchanged = path.is_empty()
        && (!rewrites && vm.runtime_version() >= tcl_dialect::TclVersion::V8_6
            || values.is_empty())
        && values.iter().all(|(key, value)| {
            value.is_none() && matches!(node.dict_lookup(&key.to_text()), Ok(None))
        });
    drop(node);
    if unchanged {
        return if is_held {
            Ok(())
        } else {
            vm.set_var(name, root)
        };
    }
    let store = |dict: &mut Value, handles: usize| {
        dict.dict_change(path, handles + snapshots, |dict| {
            for (key, value) in values {
                match value {
                    Some(value) => dict.put(&key, value),
                    None => dict.remove(&key.to_text()),
                }
            }
        })
    };
    if is_held {
        drop(root);
        return change_variable(vm, name, store).map(drop);
    }
    store(&mut root, 2).map_err(|error| refused(vm, error))?;
    vm.set_var(name, root)
}

/// `dict with dictVarName ?key ...? body` — map the keys of the dict (at the
/// `key` path) to like-named local variables, run `body`, then reflect the
/// variables back into the dictionary and store it: an originally-mapped key
/// whose variable still exists is updated, one whose variable was unset is
/// removed, and variables the body merely created are not added. The write-back
/// happens even when the body raises (matching C), after which the body's
/// completion (its result on success, else the error/break/continue/return) is
/// returned.
fn cmd_dict_with(vm: &mut Vm, rest: &[Value], invoked: &str) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    let Some((dictvar, tail)) = rest.split_first() else {
        return dict_wrong_args(invoked, "dictVarName ?key ...? script");
    };
    let Some((body, keys)) = tail.split_last() else {
        return dict_wrong_args(invoked, "dictVarName ?key ...? script");
    };
    let varname = dictvar.to_str().to_string();
    let root_dict = match read_dict_variable(vm, &varname) {
        Ok(value) => value,
        Err(failure) => return failure,
    };
    let leaf = match get_path(vm, &root_dict, keys) {
        Ok(v) => v,
        Err(c) => return c,
    };
    let leaf_pairs = match pairs(&leaf) {
        Ok(p) => p,
        Err(c) => return c,
    };
    for (k, v) in &leaf_pairs {
        if let Err(e) = vm.set_var(k, v.clone()) {
            return e;
        }
    }

    // These traversal handles are implementation detail. Keep only the
    // canonical key/value snapshot needed for write-back, so re-reading the
    // variable below observes actual Tcl aliases rather than our own handles.
    drop(leaf);
    drop(root_dict);
    let write_back = WriteBack {
        name: varname,
        path: keys.to_vec(),
        subcommand: "with",
        compiled,
        bindings: leaf_pairs
            .into_iter()
            .map(|(k, _)| (k.clone(), k))
            .collect(),
    };
    defer_body(vm, &rest[rest.len() - 2], body, write_back)
}

fn cmd_dict_for(vm: &mut Vm, rest: &[Value], invoked: &str) -> Completion<Value> {
    each_pair(vm, rest, invoked, "dict for", EachLoopMode::DictFor)
}

/// `dict map {keyVar valueVar} dictionary body` — like `dict for`, but collect
/// each iteration's body result into a new dictionary keyed by the (possibly
/// body-modified) `keyVar`. `continue` drops the pair, `break` stops, and an
/// error/`return` propagates.
fn cmd_dict_map(vm: &mut Vm, rest: &[Value], invoked: &str) -> Completion<Value> {
    each_pair(vm, rest, invoked, "dict map", EachLoopMode::DictMap)
}

/// Read the operands of a `dict for` or `dict map` and defer its loop to the
/// explicit activation stack, as `foreach` does.
fn each_pair(
    vm: &mut Vm,
    rest: &[Value],
    invoked: &str,
    name: &'static str,
    mode: EachLoopMode,
) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    let [vars, dict, body] = rest else {
        return dict_wrong_args(invoked, tcl_cmd_core::dict::for_usage(vm.runtime_version()));
    };
    let vnames = match vars.as_list() {
        Ok(v) => v,
        Err(e) => return err(e.message),
    };
    let [kvar, vvar] = vnames.as_slice() else {
        return err("must have exactly two variable names");
    };
    let ps = match dict.dict_pairs() {
        Ok(p) => p,
        Err(error) => return unreadable(&error),
    };
    if ps.is_empty() {
        return finish_for();
    }
    let (script, fatal_tail, location) = match prepare_located_body(vm, dict, body) {
        Ok(prepared) => prepared,
        Err(c) => return c,
    };
    vm.pending.each_loop = Some(EachLoopReq {
        name,
        mode,
        iterations: ps.len(),
        groups: vec![EachLoopGroup {
            vars: vec![kvar.to_str().to_string(), vvar.to_str().to_string()],
            values: ps
                .into_iter()
                .flat_map(|(key, value)| [key, value])
                .collect(),
        }],
        body: script,
        fatal_tail,
        invocation: None,
        compiled,
        location,
    });
    ok(Value::empty())
}

/// Compile a loop or `dict` body, with the parse error to raise after its commands.
pub(crate) fn prepare_body(
    vm: &mut Vm,
    body: &Value,
) -> Result<(CompiledUnit, Option<FatalTail>), Completion<Value>> {
    let evaluation = vm.script_evaluation(std::slice::from_ref(body));
    let body = body.to_str();
    let prepared = vm
        .prepare_script_commands_as(&body, evaluation)
        .map_err(|e| err(e.message))?;
    let script = match prepared.prefix {
        Some(script) => script,
        None => vm
            .compile_script_cached_as("", evaluation)
            .map_err(|e| err(e.message))?,
    };
    Ok((script, prepared.fatal_tail))
}

/// [`prepare_body`], located by `before`, the word ahead of it: C counts the
/// body's position without the subcommand word (`DictForNRCmd`).
fn prepare_located_body(
    vm: &mut Vm,
    before: &Value,
    body: &Value,
) -> Result<(CompiledUnit, Option<FatalTail>, ScriptFrame), Completion<Value>> {
    let evaluation = vm.script_evaluation(std::slice::from_ref(body));
    let location = vm.body_frame(1, before, body, evaluation);
    let (script, fatal_tail) = prepare_body(vm, body)?;
    Ok((script, fatal_tail, location))
}

/// The completion of a `dict for`, and of an empty or broken `dict map`.
pub(crate) fn finish_for() -> Completion<Value> {
    settle_control_options(ok(Value::empty()), ControlOptionPolicy::FRESH_SETTLED)
}

/// The completion of a `dict map` whose bodies gave `collected`, a flat list
/// of keys and values.
pub(crate) fn finish_map(collected: &[Value], options: Value) -> Completion<Value> {
    let pairs = Value::list(collected.to_vec()).dict_pairs();
    let map = Value::dict(pairs.expect("a flat list of keys and values"));
    settle_control_options(
        Completion::new(Code::Ok, map, options),
        ControlOptionPolicy::FRESH_FORWARDED,
    )
}

/// The variables a `dict with` or `dict update` reflects into its dictionary
/// once its body completes.
pub(crate) struct WriteBack {
    name: String,
    path: Vec<Value>,
    /// The subcommand, `with` or `update`.
    subcommand: &'static str,
    /// Whether the release compiled the command, whose own frame an error
    /// then has not.
    pub(crate) compiled: bool,
    /// Each dictionary key with the variable that holds its value.
    bindings: Vec<(String, String)>,
}

impl WriteBack {
    /// Write the variables back; the body's completion stands unless that
    /// fails.
    pub(crate) fn settle(&self, vm: &mut Vm, body: Completion<Value>) -> Completion<Value> {
        if body.code == Code::Error {
            if self.compiled {
                vm.mark_error_logged();
            } else {
                vm.append_frame_text(&format!("body of \"dict {}\"", self.subcommand));
            }
        }
        let rewrites = self.compiled && self.subcommand == "update";
        match write_back(vm, &self.name, &self.path, &self.bindings, None, rewrites) {
            Ok(()) => body,
            Err(failure) => {
                if self.compiled {
                    vm.restart_error(tcl_cmd_core::dict::write_back_instruction(self.subcommand));
                } else {
                    vm.clear_error_logged();
                }
                failure
            }
        }
    }
}

/// The body of a `dict with` or `dict update`, deferred to the explicit stack.
pub(crate) struct DictBodyReq {
    pub(crate) script: CompiledUnit,
    pub(crate) fatal_tail: Option<FatalTail>,
    pub(crate) location: ScriptFrame,
    pub(crate) write_back: WriteBack,
}

fn defer_body(
    vm: &mut Vm,
    before: &Value,
    body: &Value,
    write_back: WriteBack,
) -> Completion<Value> {
    match prepare_located_body(vm, before, body) {
        Ok((script, fatal_tail, location)) => {
            vm.pending.dict_body = Some(DictBodyReq {
                script,
                fatal_tail,
                location,
                write_back,
            });
            ok(Value::empty())
        }
        Err(failure) => write_back.settle(vm, failure),
    }
}

/// `dict update dictVar key varName ?key varName ...? body` — expose the named
/// keys as local variables, run `body`, then reflect the variables back into the
/// dictionary (an unset variable removes its key). The write-back re-reads the
/// dict variable (the body may have changed it) and runs even when the body
/// raises, after which the body's completion is returned.
fn cmd_dict_update(vm: &mut Vm, rest: &[Value], invoked: &str) -> Completion<Value> {
    const ARGUMENTS: &str = "dictVarName key varName ?key varName ...? script";
    let compiled = vm.pending.release_compiled.take().is_some();
    let [dictvar, pairs_and_body @ ..] = rest else {
        return dict_wrong_args(invoked, ARGUMENTS);
    };
    let Some((body, kv)) = pairs_and_body.split_last() else {
        return dict_wrong_args(invoked, ARGUMENTS);
    };
    if kv.is_empty() || !kv.len().is_multiple_of(2) {
        return dict_wrong_args(invoked, ARGUMENTS);
    }
    let dname = dictvar.to_str().to_string();
    let cur = match read_dict_variable(vm, &dname) {
        Ok(value) => value,
        Err(failure) => return failure,
    };
    if let Err(error) = cur.dict_len() {
        return unreadable(&error);
    }
    // Bind each key's value to its variable (a missing key leaves it unset).
    let mut i = 0;
    while i + 1 < kv.len() {
        let var = kv[i + 1].to_str();
        match cur.dict_lookup(&kv[i].to_text()).ok().flatten() {
            Some(v) => {
                if let Err(e) = vm.set_var(&var, v) {
                    return e;
                }
            }
            // A missing variable is no error here; a confined removal is.
            None => {
                if let Err(e) = vm.unset_one(&var, false) {
                    return e;
                }
            }
        }
        i += 2;
    }
    // The initial read is a command-internal handle, not a Tcl-level alias.
    // Release it before the post-body COW decision.
    drop(cur);
    let bindings: Vec<_> = kv
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, var]| (key.to_str().to_string(), var.to_str().to_string()))
        .collect();
    let write_back = WriteBack {
        name: dname,
        path: Vec::new(),
        subcommand: "update",
        compiled,
        bindings,
    };
    defer_body(vm, &rest[rest.len() - 2], body, write_back)
}

/// `dict filter dictionary script {keyVar valueVar} body` — the Family-B `script`
/// filter type (the pure `key`/`value` globs are handled by the shared
/// `tcl_cmd_core::dict` core, which returns `None` only for `script`). Keeps each
/// pair whose body result is true; the body's completion code drives the loop
/// (OK ⇒ keep iff true; CONTINUE ⇒ skip; BREAK ⇒ stop; else ⇒ propagate).
fn cmd_dict_filter(vm: &mut Vm, rest: &[Value], invoked: &str) -> Completion<Value> {
    let [dict, _script, vars, body] = rest else {
        return dict_wrong_args(
            invoked,
            "dictionary script {keyVarName valueVarName} filterScript",
        );
    };
    let ps = match dict.dict_pairs() {
        Ok(p) => p,
        Err(error) => return unreadable(&error),
    };
    let vnames = match vars.as_list() {
        Ok(v) => v,
        Err(e) => return err(e.message),
    };
    let [kvar, vvar] = vnames.as_slice() else {
        return err("must have exactly two variable names");
    };
    let body_src = body.to_str();
    let evaluation = vm.script_evaluation(std::slice::from_ref(body));
    let location = vm.literal_argument_location(1, vars);
    let mut kept: Vec<(Value, Value)> = Vec::new();
    for (k, v) in ps {
        let stores = [(kvar, k.clone()), (vvar, v.clone())];
        for (position, (target, value)) in stores.into_iter().enumerate() {
            let target = target.to_str();
            if let Err(e) = vm.set_var(&target, value) {
                return vm.loop_store_failed(e, ("dict filter", position, &target), false);
            }
        }
        match vm.eval_source_with_location(&body_src, evaluation, location.clone()) {
            Ok(c) => match c.code {
                Code::Ok => match c.result.as_bool() {
                    Ok(true) => kept.push((k, v)),
                    Ok(false) => {}
                    Err(e) => return err(e.message),
                },
                Code::Continue => {}
                Code::Break => break,
                Code::Error => {
                    vm.append_frame_line("\"dict filter\" script");
                    return c;
                }
                _ => return c,
            },
            Err(e) => return err(e.message),
        }
    }
    ok(Value::dict(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dict `Value`'s top-level `(key, value-string)` pairs.
    fn top_pairs(v: &Value) -> Vec<(String, String)> {
        pairs(v)
            .expect("dict value is a valid list")
            .into_iter()
            .map(|(k, val)| (k, val.to_str().to_string()))
            .collect()
    }

    fn set_in(
        vm: &mut Vm,
        dict: &Value,
        keys: &[Value],
        value: Value,
    ) -> Result<Value, Completion<Value>> {
        vm.set_var("d", dict.clone())?;
        set_path(vm, "d", keys, value)
    }

    fn unset_in(vm: &mut Vm, dict: &Value, keys: &[Value]) -> Result<Value, Completion<Value>> {
        vm.set_var("d", dict.clone())?;
        unset_path(vm, "d", keys)
    }

    /// `set_path`/`unset_path` recursing once per multi-key `dict
    /// set`/`dict unset` path segment natively has no depth cap: an
    /// unguarded `dict set d {*}[lrepeat 100000 k] v` overflows the native
    /// stack (SIGABRT), empirically between depth 3000 and 3500 on a 2 MiB
    /// thread (`cargo test`'s per-test default). The iterative
    /// implementation (mirroring `get_path`'s existing iterative style) has
    /// no such cap; this test checks `set_path`'s result for exact
    /// correctness at depth 2000, comfortably past that crash range —
    /// descending back down through the same key at every level must land
    /// on the value that was set, not merely survival.
    ///
    /// Deliberately NOT 50,000+: a dict this deep is represented as an
    /// equally deep nested `Value::list` chain, and `Value` has no custom
    /// `Drop` impl — the compiler-generated recursive drop glue that runs
    /// when `set`/`cur` go out of scope at the end of this test is its own,
    /// unrelated native-stack risk (empirically, SIGABRT between depth 3500
    /// and 4000 on a 2 MiB thread for construction+drop alone), a separate
    /// concern in `Value`'s representation itself, out of scope here.
    #[test]
    fn deeply_nested_dict_set_and_unset_survive() {
        const DEPTH: usize = 2_000;
        let vm = &mut Vm::new();
        let keys: Vec<Value> = (0..DEPTH).map(|_| Value::string("k")).collect();
        let set =
            set_in(vm, &Value::empty(), &keys, Value::string("v")).expect("set_path survives");
        let mut cur = set.clone();
        for _ in 0..DEPTH {
            let ps = pairs(&cur).expect("valid dict at every level");
            assert_eq!(ps.len(), 1);
            assert_eq!(ps[0].0, "k");
            cur = ps[0].1.clone();
        }
        assert_eq!(&*cur.to_str(), "v");

        // `unset_path` must also survive the same depth — the assertion is
        // that it returns at all, not the exact shape of what remains (each
        // level's "k" entry survives holding an emptied-out subdict, matching
        // `dict unset`'s "leaf only" removal semantics — the whole chain does
        // not collapse away).
        let _ = unset_in(vm, &set, &keys).expect("unset_path survives");
    }

    /// A moderately nested `dict set`/`dict unset` path (well within
    /// realistic use) is byte-for-byte unaffected by the iterative
    /// rewrite.
    #[test]
    fn moderately_nested_dict_set_and_unset_unaffected() {
        let vm = &mut Vm::new();
        let s = Value::string;

        // `dict set {} a 1` -> {a 1}.
        let d = set_in(vm, &Value::list(vec![]), &[s("a")], s("1")).unwrap();
        assert_eq!(top_pairs(&d), [("a".into(), "1".into())]);

        // Updating an existing key keeps its position (order-preserving).
        let base = Value::list(vec![s("a"), s("1"), s("b"), s("2")]);
        let updated = set_in(vm, &base, &[s("a")], s("9")).unwrap();
        assert_eq!(
            top_pairs(&updated),
            [("a".into(), "9".into()), ("b".into(), "2".into())]
        );

        // A new key appends at the end.
        let appended = set_in(vm, &base, &[s("c")], s("3")).unwrap();
        assert_eq!(
            top_pairs(&appended),
            [
                ("a".into(), "1".into()),
                ("b".into(), "2".into()),
                ("c".into(), "3".into())
            ]
        );

        // A multi-key path auto-vivifies intermediate dicts.
        let nested = set_in(vm, &Value::list(vec![]), &[s("a"), s("b")], s("1")).unwrap();
        assert_eq!(top_pairs(&nested), [("a".into(), "b 1".into())]);

        // Removing a present key drops just that pair.
        let removed = unset_in(vm, &base, &[s("a")]).unwrap();
        assert_eq!(top_pairs(&removed), [("b".into(), "2".into())]);

        // Removing an absent key leaves the dict unchanged.
        let untouched = unset_in(vm, &base, &[s("z")]).unwrap();
        assert_eq!(
            top_pairs(&untouched),
            [("a".into(), "1".into()), ("b".into(), "2".into())]
        );

        // A nested unset rewrites only the inner dict.
        let inner = Value::list(vec![s("b"), s("1"), s("c"), s("2")]);
        let outer = Value::list(vec![s("a"), inner]);
        let nested_unset = unset_in(vm, &outer, &[s("a"), s("b")]).unwrap();
        assert_eq!(top_pairs(&nested_unset), [("a".into(), "c 2".into())]);

        // A missing intermediate key is C's lookup failure (tclsh 9.0.4).
        let Err(absent) = unset_in(vm, &outer, &[s("a"), s("z"), s("q")]) else {
            panic!("a missing intermediate key must fail");
        };
        assert_eq!(
            &*absent.result.to_str(),
            "key \"z\" not known in dictionary"
        );
    }
}
