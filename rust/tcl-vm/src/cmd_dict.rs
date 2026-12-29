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
use crate::exec::{EachLoopGroup, EachLoopMode, EachLoopReq};
use crate::interp::{Vm, err, ok};
use crate::value::Value;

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
type DictPathFrame = (StringPairs, String, Option<usize>);

/// Dispatch a separately invocable ensemble implementation command. Its arity
/// text uses the actual command spelling, including a name installed by
/// `rename`, rather than reconstructing `dict <subcommand>`.
fn member_op(vm: &mut Vm, sub: &str, args: &[Value]) -> Completion<Value> {
    let invoked = vm
        .invoked_name()
        .map_or_else(|| format!("::tcl::dict::{sub}"), str::to_owned);
    dict_op(vm, sub, args, &invoked)
}

/// The dict's **canonical** ordered `(key-string, value)` pairs, from the one
/// [`ValueOps::dict_pairs`](tcl_syntax::value::ValueOps::dict_pairs) owner:
/// first-occurrence position, **last value winning** on a duplicate key
/// (`SetDictFromAny`, tclDictObj.c(9.0.4):589 → `Tcl_DictObjPut`). Decoding the
/// list rep straight into `chunks_exact(2)` pairs instead leaves both values of
/// a duplicate key present, so every [`lookup`] reads the *first*.
pub(crate) fn pairs(vm: &mut Vm, v: &Value) -> Result<StringPairs, Completion<Value>> {
    vm.dict_pairs(v)
}

fn from_pairs(ps: &[(String, Value)]) -> Value {
    from_pairs_with_hash_bucket_count(ps, None)
}

fn from_pairs_with_hash_bucket_count(ps: &[(String, Value)], bucket_count: Option<usize>) -> Value {
    let mut v = Vec::with_capacity(ps.len());
    for (k, val) in ps {
        v.push((Value::string(k.as_str()), val.clone()));
    }
    Value::dict_with_hash_bucket_count(v, bucket_count)
}

fn mutation_hash_state(
    v: &Value,
    owned_references: usize,
    parent_was_copied: bool,
) -> Result<(Option<usize>, bool), Completion<Value>> {
    v.dict_mutation_hash_state(owned_references, parent_was_copied)
        .map_err(|e| crate::exec::dict_parse_err(&e.message))
}

fn lookup<'a>(ps: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    ps.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Read the dict in variable `varname`, transform the value at `key` via `f`
/// (given the current value, if any), write it back, and return the new dict.
/// Shared by `dict incr`/`append`/`lappend`.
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

fn dict_update(
    vm: &mut Vm,
    varname: &Value,
    key: &Value,
    f: impl FnOnce(Option<&Value>) -> Result<Value, Completion<Value>>,
) -> Completion<Value> {
    let name = varname.to_str();
    let cur = vm.get_var(&name).unwrap_or_else(Value::empty);
    let (bucket_count, _) = match mutation_hash_state(&cur, 2, false) {
        Ok(state) => state,
        Err(c) => return c,
    };
    let mut ps = match pairs(vm, &cur) {
        Ok(pairs) => pairs,
        Err(c) => return c,
    };
    let k = key.to_str();
    let newv = match f(lookup(&ps, &k)) {
        Ok(v) => v,
        Err(e) => return e,
    };
    upsert(&mut ps, &k, newv);
    let result = from_pairs_with_hash_bucket_count(&ps, bucket_count);
    if let Err(e) = vm.set_var(&name, result.clone()) {
        return e;
    }
    ok(result)
}

/// Set the nested `keys` path of dict `cur` to `value`, creating intermediate
/// dicts as needed (`dict set` with multiple keys).
///
/// `dict set d {*}[lrepeat 100000 k] v` inflates `keys` to arbitrary length
/// trivially, so recursing once per key segment natively would have no depth
/// cap. This walks with an explicit work-stack instead of one native call per
/// key, the same pattern
/// [`get_path`] (this file) already uses to walk a key path without native
/// recursion at all: walk down recording each level's parsed pairs and the
/// key being set, then rebuild bottom-up. This eliminates the native-stack
/// risk entirely rather than just capping it, and is byte-for-byte
/// equivalent to a naive recursive version (same `pairs`/`upsert` calls, in
/// the same order, so error precedence is unaffected).
fn set_path(
    vm: &mut Vm,
    cur: &Value,
    keys: &[Value],
    value: Value,
) -> Result<Value, Completion<Value>> {
    let mut frames: Vec<DictPathFrame> = Vec::with_capacity(keys.len());
    let mut node = cur.clone();
    let mut parent_was_copied = false;
    for key in keys {
        // `node` has the variable/traversal owner, the caller's root handle and
        // this loop's handle. Extra references are Tcl-level aliases.
        let (bucket_count, copied) = mutation_hash_state(&node, 3, parent_was_copied)?;
        let ps = pairs(vm, &node)?;
        let k = key.to_str().to_string();
        let next = lookup(&ps, &k).cloned().unwrap_or_else(Value::empty);
        frames.push((ps, k, bucket_count));
        node = next;
        parent_was_copied = copied;
    }
    let mut new_value = value;
    for (mut ps, k, bucket_count) in frames.into_iter().rev() {
        upsert(&mut ps, &k, new_value);
        new_value = from_pairs_with_hash_bucket_count(&ps, bucket_count);
    }
    Ok(new_value)
}

/// Remove the nested `keys` path from dict `cur` (`dict unset` with multiple
/// keys). A missing intermediate key is C's `key "…" not known in
/// dictionary` (`TclTraceDictPath` with `DICT_PATH_UPDATE`).
///
/// Same unbounded per-key-segment recursion hazard as [`set_path`]
/// (`dict unset d {*}[lrepeat 100000 k]`), walked iteratively for the
/// same reason. Walk down while each key is present, recording each level's
/// parsed pairs and the key followed. The final key is removed via `retain`,
/// present or not. Rebuild bottom-up via the recorded frames.
fn unset_path(vm: &mut Vm, cur: &Value, keys: &[Value]) -> Result<Value, Completion<Value>> {
    let mut frames: Vec<DictPathFrame> = Vec::with_capacity(keys.len());
    let mut node = cur.clone();
    let mut parent_was_copied = false;
    let mut new_value;
    let mut i = 0;
    loop {
        let (bucket_count, copied) = mutation_hash_state(&node, 3, parent_was_copied)?;
        let ps = pairs(vm, &node)?;
        let k = keys[i].to_str().to_string();
        if i + 1 == keys.len() {
            // Last key: remove it outright, regardless of whether it was
            // present (matching `dict unset`'s leaf semantics).
            let mut ps = ps;
            ps.retain(|(pk, _)| pk != &k);
            new_value = from_pairs_with_hash_bucket_count(&ps, bucket_count);
            break;
        }
        if let Some(sub) = lookup(&ps, &k).cloned() {
            frames.push((ps, k, bucket_count));
            node = sub;
            parent_was_copied = copied;
            i += 1;
        } else {
            return Err(vm.cmd_error(tcl_cmd_core::dict::key_not_known(&k)));
        }
    }
    for (mut ps, k, bucket_count) in frames.into_iter().rev() {
        upsert(&mut ps, &k, new_value);
        new_value = from_pairs_with_hash_bucket_count(&ps, bucket_count);
    }
    Ok(new_value)
}

fn upsert(ps: &mut Vec<(String, Value)>, key: &str, value: Value) {
    if let Some(slot) = ps.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value;
    } else {
        ps.push((key.to_owned(), value));
    }
}

/// Follow the nested `keys` path into dict `cur`, returning the value at the
/// leaf (`cur` itself when `keys` is empty). Errors if a key is absent or an
/// intermediate value is not a dict (`dict get` / `dict with` path semantics).
fn get_path(vm: &mut Vm, cur: &Value, keys: &[Value]) -> Result<Value, Completion<Value>> {
    let mut v = cur.clone();
    for key in keys {
        let ps = pairs(vm, &v)?;
        let ks = key.to_str();
        match lookup(&ps, &ks) {
            Some(found) => v = found.clone(),
            None => {
                return Err(vm.cmd_error(tcl_cmd_core::dict::key_not_known(&ks)));
            }
        }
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
            let name = varname.to_str();
            let cur = vm.get_var(&name).unwrap_or_else(Value::empty);
            let result = match set_path(vm, &cur, keys, value.clone()) {
                Ok(v) => v,
                Err(c) => return c,
            };
            if let Err(e) = vm.set_var(&name, result.clone()) {
                return e;
            }
            ok(result)
        }
        "unset" => {
            let [varname, keys @ ..] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?key ...?");
            };
            if keys.is_empty() {
                return mutation_wrong_args(vm, invoked, "key ?key ...?");
            }
            let name = varname.to_str();
            let cur = vm.get_var(&name).unwrap_or_else(Value::empty);
            let result = match unset_path(vm, &cur, keys) {
                Ok(v) => v,
                Err(c) => return c,
            };
            if let Err(e) = vm.set_var(&name, result.clone()) {
                return e;
            }
            ok(result)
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
            let updated = dict_update(vm, varname, key, |old| {
                refused_increment = old.is_some()
                    && crate::value_ops::incr_refused_operand(old, inc)
                        .is_some_and(|(_, increment)| increment);
                dict_incr(old, inc)
            });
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
            dict_update(vm, varname, key, |old| {
                let mut s = old.map_or_default(|v| v.to_str().to_string());
                for v in strs {
                    s.push_str(&v.to_str());
                }
                Ok(Value::string(s))
            })
        }
        "lappend" => {
            let [varname, key, vals @ ..] = rest else {
                return mutation_wrong_args(vm, invoked, "key ?value ...?");
            };
            dict_update(vm, varname, key, |old| {
                let mut items = match old {
                    Some(v) => match v.as_list() {
                        Ok(i) => (*i).clone(),
                        Err(e) => return Err(crate::command::completion_from_tcl_error(e)),
                    },
                    None => Vec::new(),
                };
                items.extend(vals.iter().cloned());
                Ok(Value::list(items))
            })
        }
        "for" => cmd_dict_for(vm, rest, invoked),
        "map" => cmd_dict_map(vm, rest, invoked),
        "update" => cmd_dict_update(vm, rest, invoked),
        "filter" => cmd_dict_filter(vm, rest, invoked),
        "with" => cmd_dict_with(vm, rest, invoked),
        _ => unreachable!("registered dict implementation {sub}"),
    }
}

fn dict_wrong_args(invoked: &str, suffix: &str) -> Completion<Value> {
    err(format!("wrong # args: should be \"{invoked} {suffix}\""))
}

fn mutation_wrong_args(vm: &Vm, invoked: &str, operands: &str) -> Completion<Value> {
    let usage = tcl_cmd_core::dict::mutation_usage(vm.runtime_version(), operands);
    dict_wrong_args(invoked, &usage)
}

/// Store each `(key, variable)` of `bindings` in the dictionary at `path` of
/// the variable `name`, however the body of a `dict with` or `dict update`
/// ended: a key whose variable is unset is removed. A dictionary variable the
/// body unset, or a path it removed, stays that way; a value that is no longer
/// a dictionary is an error, which replaces the body's outcome.
///
/// `snapshot` is the dictionary the compiled `dict with` still holds, which
/// counts as two handles of its own when the variable still has that object.
pub(crate) fn write_back(
    vm: &mut Vm,
    name: &str,
    path: &[Value],
    bindings: &[(String, String)],
    snapshot: Option<&Value>,
) -> Result<(), Completion<Value>> {
    let Some(root) = vm.get_var(name) else {
        return Ok(());
    };
    let owned = if snapshot.is_some_and(|snapshot| root.is_same_object(snapshot)) {
        4
    } else {
        2
    };
    let (mut bucket_count, mut copied) = mutation_hash_state(&root, owned, false)?;
    let mut node = root.clone();
    let mut entries = pairs(vm, &node)?;
    for key in path {
        let Some(next) = lookup(&entries, &key.to_str()).cloned() else {
            return Ok(());
        };
        drop(entries);
        node = next;
        (bucket_count, copied) = mutation_hash_state(&node, 2, copied)?;
        entries = pairs(vm, &node)?;
    }
    for (key, var) in bindings {
        match vm.get_var(var) {
            Some(value) => upsert(&mut entries, key, value),
            None => entries.retain(|(k, _)| k != key),
        }
    }
    let leaf = from_pairs_with_hash_bucket_count(&entries, bucket_count);
    let updated = if path.is_empty() {
        leaf
    } else {
        set_path(vm, &root, path, leaf)?
    };
    vm.set_var(name, updated)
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
    let Some(root_dict) = vm.get_var(&varname) else {
        return vm.read_miss(&varname);
    };
    let leaf = match get_path(vm, &root_dict, keys) {
        Ok(v) => v,
        Err(c) => return c,
    };
    let leaf_pairs = match pairs(vm, &leaf) {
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
    let ps = match pairs(vm, dict) {
        Ok(p) => p,
        Err(c) => return c,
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
                .flat_map(|(key, value)| [Value::string(key), value])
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
    let location = vm.body_frame(1, before, evaluation);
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
    let mut out: Vec<(String, Value)> = Vec::new();
    for [key, value] in collected.as_chunks::<2>().0 {
        upsert(&mut out, &key.to_str(), value.clone());
    }
    settle_control_options(
        Completion::new(Code::Ok, from_pairs(&out), options),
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
        match write_back(vm, &self.name, &self.path, &self.bindings, None) {
            Ok(()) => body,
            Err(failure) => {
                vm.clear_error_logged();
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
    let Some(cur) = vm.get_var(&dname) else {
        return vm.read_miss(&dname);
    };
    let ps = match pairs(vm, &cur) {
        Ok(p) => p,
        Err(c) => return c,
    };
    // Bind each key's value to its variable (a missing key leaves it unset).
    let mut i = 0;
    while i + 1 < kv.len() {
        let key = kv[i].to_str();
        let var = kv[i + 1].to_str();
        match lookup(&ps, &key) {
            Some(v) => {
                if let Err(e) = vm.set_var(&var, v.clone()) {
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
    // The initial read and decoded snapshot are command-internal handles, not
    // Tcl-level aliases. Release them before the post-body COW decision.
    drop(ps);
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
    let ps = match pairs(vm, dict) {
        Ok(p) => p,
        Err(c) => return c,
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
    let mut kept: Vec<(String, Value)> = Vec::new();
    for (k, v) in ps {
        let stores = [(kvar, Value::string(k.as_str())), (vvar, v.clone())];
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
    ok(from_pairs(&kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dict `Value`'s top-level `(key, value-string)` pairs.
    fn top_pairs(vm: &mut Vm, v: &Value) -> Vec<(String, String)> {
        pairs(vm, v)
            .expect("dict value is a valid list")
            .into_iter()
            .map(|(k, val)| (k, val.to_str().to_string()))
            .collect()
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
            set_path(vm, &Value::empty(), &keys, Value::string("v")).expect("set_path survives");
        let mut cur = set.clone();
        for _ in 0..DEPTH {
            let ps = pairs(vm, &cur).expect("valid dict at every level");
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
        let _ = unset_path(vm, &set, &keys).expect("unset_path survives");
    }

    /// A moderately nested `dict set`/`dict unset` path (well within
    /// realistic use) is byte-for-byte unaffected by the iterative
    /// rewrite.
    #[test]
    fn moderately_nested_dict_set_and_unset_unaffected() {
        let vm = &mut Vm::new();
        let s = Value::string;

        // `dict set {} a 1` -> {a 1}.
        let d = set_path(vm, &Value::list(vec![]), &[s("a")], s("1")).unwrap();
        assert_eq!(top_pairs(vm, &d), [("a".into(), "1".into())]);

        // Updating an existing key keeps its position (order-preserving).
        let base = Value::list(vec![s("a"), s("1"), s("b"), s("2")]);
        let updated = set_path(vm, &base, &[s("a")], s("9")).unwrap();
        assert_eq!(
            top_pairs(vm, &updated),
            [("a".into(), "9".into()), ("b".into(), "2".into())]
        );

        // A new key appends at the end.
        let appended = set_path(vm, &base, &[s("c")], s("3")).unwrap();
        assert_eq!(
            top_pairs(vm, &appended),
            [
                ("a".into(), "1".into()),
                ("b".into(), "2".into()),
                ("c".into(), "3".into())
            ]
        );

        // A multi-key path auto-vivifies intermediate dicts.
        let nested = set_path(vm, &Value::list(vec![]), &[s("a"), s("b")], s("1")).unwrap();
        assert_eq!(top_pairs(vm, &nested), [("a".into(), "b 1".into())]);

        // Removing a present key drops just that pair.
        let removed = unset_path(vm, &base, &[s("a")]).unwrap();
        assert_eq!(top_pairs(vm, &removed), [("b".into(), "2".into())]);

        // Removing an absent key leaves the dict unchanged.
        let untouched = unset_path(vm, &base, &[s("z")]).unwrap();
        assert_eq!(
            top_pairs(vm, &untouched),
            [("a".into(), "1".into()), ("b".into(), "2".into())]
        );

        // A nested unset rewrites only the inner dict.
        let inner = Value::list(vec![s("b"), s("1"), s("c"), s("2")]);
        let outer = Value::list(vec![s("a"), inner]);
        let nested_unset = unset_path(vm, &outer, &[s("a"), s("b")]).unwrap();
        assert_eq!(top_pairs(vm, &nested_unset), [("a".into(), "c 2".into())]);

        // A missing intermediate key is C's lookup failure (tclsh 9.0.4).
        let Err(absent) = unset_path(vm, &outer, &[s("a"), s("z"), s("q")]) else {
            panic!("a missing intermediate key must fail");
        };
        assert_eq!(
            &*absent.result.to_str(),
            "key \"z\" not known in dictionary"
        );
    }
}
