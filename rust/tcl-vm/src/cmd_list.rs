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

use std::rc::Rc;

use tcl_cmd_core::list as list_core;
use tcl_dialect::TclVersion;
use tcl_runtime_api::Completion;

use crate::command::err_with_code;
use crate::interp::{Vm, err, err_wrong_args, ok};
use crate::value::Value;

/// Map a portable `tcl-cmd-core` result onto the VM's `Completion`.
fn adapt(
    vm: &mut Vm,
    run: impl FnOnce(&mut Vm) -> Result<Value, tcl_cmd_core::CmdError>,
) -> Completion<Value> {
    match run(vm) {
        Ok(v) => ok(v),
        Err(e) => vm.cmd_error(e),
    }
}

pub(crate) fn register(vm: &mut Vm) {
    vm.register("list", cmd_list);
    vm.register("llength", cmd_llength);
    vm.register("lindex", cmd_lindex);
    vm.register("lrange", cmd_lrange);
    vm.register("lappend", cmd_lappend);
    vm.register("lassign", cmd_lassign);
    vm.register("lreverse", cmd_lreverse);
    vm.register("lrepeat", cmd_lrepeat);
    vm.register("linsert", cmd_linsert);
    vm.register("lreplace", cmd_lreplace);
    vm.register("ledit", cmd_ledit);
    vm.register("lremove", cmd_lremove);
    vm.register("lset", cmd_lset);
    vm.register("lpop", cmd_lpop);
    vm.register("lsearch", cmd_lsearch);
    vm.register("lsort", cmd_lsort);
    vm.register("concat", cmd_concat);
    vm.register("join", cmd_join);
    vm.register("split", cmd_split);
}

fn as_list(v: &Value) -> Result<Rc<Vec<Value>>, Completion<Value>> {
    v.as_list().map_err(|e| err(e.message))
}

fn cmd_list(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    ok(list_core::list(vm, args))
}

fn cmd_llength(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [l] => adapt(vm, |vm| list_core::llength(vm, l)),
        _ => err_wrong_args("llength list"),
    }
}

fn cmd_lindex(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((list, idxs)) = args.split_first() else {
        return err_wrong_args(list_core::lindex_usage(vm.runtime_version()));
    };
    adapt(vm, |vm| list_core::lindex(vm, list, idxs))
}

fn cmd_lrange(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [list, from, to] = args else {
        return err_wrong_args("lrange list first last");
    };
    adapt(vm, |vm| list_core::lrange(vm, list, from, to))
}

fn cmd_lappend(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((name, vals)) = args.split_first() else {
        return err_wrong_args("lappend varName ?value ...?");
    };
    let n = name.to_str();
    if !vals.is_empty()
        && let Some(stored) = vm.extend_held_list(&n, None, vals)
    {
        vm.pending.release_compiled.take();
        return ok(stored);
    }
    // The dispatched `lappend` is C's `Tcl_LappendObjCmd`, which fetches
    // through `TclPtrGetVarIdx` in both its forms (`tclVar.c` 9.0.4:2895 and
    // :2944), so the read trace fires before the store.
    // The instruction a script compiled in a procedure's frame gets does not.
    let compiled = vm.pending.release_compiled.take().is_some() && vm.in_compiled_frame();
    let cur = if compiled {
        vm.var_get(&n)
    } else {
        vm.read_for_update(&n)
    };
    if vals.is_empty() {
        // `lappend var` with no values returns the variable's current value
        // *unchanged*: Tcl shimmer-validates it as a list (so a malformed value
        // errors) but never re-renders the string representation — re-rendering
        // would canonically requote elements (a leading `#` → `{#}`), diverging
        // from C Tcl. An unset variable is created as the empty string.
        return match cur {
            Some(v) => match as_list(&v) {
                Ok(_) => ok(v),
                Err(c) => c,
            },
            None => match vm.store_var_result(&n, Value::empty()) {
                Ok(stored) => ok(stored),
                Err(e) => e,
            },
        };
    }
    // The COW-aware list append (rebuilds here; in place on the WASM runtime)
    // is shared via `tcl_cmd_core::var::lappend_value`; the single store fires the
    // write trace once.
    let result = match tcl_cmd_core::var::lappend_value(vm, cur, vals) {
        Ok(v) => v,
        Err(e) => return err(e.message()),
    };
    match vm.store_var_result(&n, result) {
        Ok(stored) => ok(stored),
        Err(e) => e,
    }
}

fn cmd_lassign(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((list, names)) = args.split_first() else {
        return err_wrong_args("lassign list ?varName ...?");
    };
    if names.is_empty() && vm.runtime_version() < TclVersion::V8_6 {
        return err_wrong_args("lassign list ?varName ...?");
    }
    let items = match as_list(list) {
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
        _ => err_wrong_args("lreverse list"),
    }
}

fn cmd_lremove(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [l, indices @ ..] => adapt(vm, |vm| list_core::lremove(vm, l, indices)),
        _ => err_wrong_args("lremove list ?index ...?"),
    }
}

fn cmd_lrepeat(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    if let Some(usage) = list_core::lrepeat_usage(args.len(), release) {
        return err_wrong_args(usage);
    }
    adapt(vm, |vm| {
        list_core::lrepeat(vm, &args[0], &args[1..], release)
    })
}

fn cmd_linsert(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [list, index, elems @ ..] = args else {
        return err_wrong_args("linsert list index ?element ...?");
    };
    adapt(vm, |vm| list_core::linsert(vm, list, index, elems))
}

fn cmd_lreplace(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [list, from, to, rest @ ..] = args else {
        return err_wrong_args("lreplace list first last ?element ...?");
    };
    let release = vm.runtime_version();
    adapt(vm, |vm| {
        list_core::lreplace(vm, list, from, to, rest, release)
    })
}

/// The value of the variable `name`, its read traces run.
fn read_list_var(vm: &mut Vm, name: &str) -> Result<Value, Completion<Value>> {
    vm.read_var_traced_or_miss(name)?
        .map_err(|miss| vm.traced_read_miss(name, miss, tcl_cmd_core::VarLookup::Name))
}

/// `ledit listVar first last ?element ...?` — the in-place `lreplace` (Tcl 9)
/// over the shared [`list_core::ledit`] core: replace the `first..last` range of
/// the list held in `listVar` with the given elements, store the result back
/// into the variable, and return it. The write goes through `var_set`, so it
/// fires the variable's write traces.
fn cmd_ledit(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name, from, to, rest @ ..] = args else {
        return err_wrong_args("ledit listVar first last ?element ...?");
    };
    let n = name.to_str();
    let cur = match read_list_var(vm, &n) {
        Ok(cur) => cur,
        Err(e) => return e,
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
        return err_wrong_args("lset listVar ?index? ?index ...? value");
    }
    let n = args[0].to_str();
    let value = args.last().expect("args.len() >= 2");
    let indices = &args[1..args.len() - 1];
    let cur = match read_list_var(vm, &n) {
        Ok(cur) => cur,
        Err(e) => return e,
    };
    let new = match vm.lset_held_list(Some(&n), cur, indices, value.clone()) {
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
        return err_wrong_args("lpop listvar ?index?");
    };
    let n = name.to_str();
    let cur = match read_list_var(vm, &n) {
        Ok(cur) => cur,
        Err(e) => return e,
    };
    let release = vm.runtime_version();
    let (removed, rest) = match list_core::lpop(vm, &cur, indices, release) {
        Ok(r) => r,
        Err(e) => return vm.cmd_error(e),
    };
    if let Err(e) = vm.var_set(&n, rest) {
        return e;
    }
    ok(removed)
}

/// `lsearch ?-option value ...? list pattern` — a thin adapter over the shared
/// [`tcl_cmd_core::lsearch`] core, driven by the VM's `regex`-crate engine for
/// `-regexp`, with the full option set and the Tcl errorCodes the core carries.
fn cmd_lsearch(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let version = vm.runtime_version();
    match tcl_cmd_core::lsearch::lsearch::<Vm, crate::cmd_regexp::CrateEngine>(vm, args, version) {
        Ok(v) => ok(v),
        Err(e) => framed_err(vm, &e.message, e.code.as_deref(), e.frame.as_deref()),
    }
}

/// An error completion from a core's message bytes and optional `-errorcode`.
fn coded_err(message: &[u8], code: Option<impl AsRef<[u8]>>) -> Completion<Value> {
    let message = String::from_utf8_lossy(message).into_owned();
    match code {
        Some(code) => err_with_code(message, &String::from_utf8_lossy(code.as_ref())),
        None => err(message),
    }
}

/// [`coded_err`], with the `errorInfo` line the core adds to it.
fn framed_err(
    vm: &mut Vm,
    message: &[u8],
    code: Option<&[u8]>,
    frame: Option<&str>,
) -> Completion<Value> {
    let error = coded_err(message, code);
    if let Some(frame) = frame {
        vm.seed_error_info_frame(&error.result.to_str(), &format!("\n    ({frame})"));
    }
    error
}

/// `lsort ?-option value ...? list` — a thin adapter over the shared
/// [`tcl_cmd_core::lsort`] core, with `-index`/`-stride`/`-indices` and
/// `-command` (the comparator evaluates Tcl through `vm.dispatch`) alongside
/// the comparison modes.
fn cmd_lsort(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    use tcl_cmd_core::lsort::{Lsort, build_command, prepare, sort_command};
    let release = vm.runtime_version();
    let mut job = match prepare(vm, args, release) {
        Ok(Lsort::Done(v)) => return ok(v),
        Ok(Lsort::Command(job)) => job,
        Err(e) => return framed_err(vm, &e.message, e.code, e.frame.as_deref()),
    };
    // `-command`: split the comparison prefix into words, run the reentrant merge
    // sort over the VM comparator (no `ValueOps` borrow during the eval), build.
    let prefix = match job.cmd_prefix.as_list() {
        Ok(w) => w,
        Err(e) => return err(e.message),
    };
    if let Err(c) = sort_command(&mut job, |a, b| vm_compare(vm, &prefix, a, b)) {
        return c;
    }
    ok(build_command(vm, &job))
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
    let comp = vm.dispatch(&name.to_str(), &argv);
    if !comp.code.is_ok() {
        if comp.code == tcl_runtime_api::Code::Error {
            let mut words = vec![name.clone()];
            words.extend(argv);
            let message = comp.result.to_str();
            vm.log_callback_command(&words, &message);
            vm.seed_error_info_frame(&message, "\n    (-compare command)");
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
    adapt(vm, |vm| list_core::concat(vm, args))
}

fn cmd_join(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    match args {
        [l] => adapt(vm, |vm| list_core::join(vm, l, None)),
        [l, s] => adapt(vm, |vm| list_core::join(vm, l, Some(s))),
        _ => err_wrong_args("join list ?joinString?"),
    }
}

fn cmd_split(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let model = vm.runtime_version().string_character_model();
    match args {
        [s] => ok(list_core::split_with_model(vm, s, None, model)),
        [s, c] => ok(list_core::split_with_model(vm, s, Some(c), model)),
        _ => err_wrong_args("split string ?splitChars?"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::TclVersion;

    /// The shared `lpop` core under the VM's default release.
    fn lpop(list: &Value, indices: &[Value]) -> Result<(Value, Value), tcl_cmd_core::CmdError> {
        let mut vm = Vm::new();
        list_core::lpop(&mut vm, list, indices, TclVersion::V9_0)
    }

    /// `lpop` recursing once per index in its (possibly nested) index path
    /// natively has no depth cap: an unguarded `lpop v {*}[lrepeat 100000 0]`
    /// empirically overflows the native stack (SIGABRT) between depth 1600
    /// and 1800 on a 2 MiB thread (`cargo test`'s per-test default). The
    /// shared core walks the path iteratively; this test checks the result
    /// for exact correctness at depth 2000, comfortably past that crash range
    /// — the right leaf comes back out, and the trimmed list has the same
    /// shape as the input, not merely survival.
    ///
    /// Deliberately NOT 50,000+: constructing (and, at the end of this
    /// test, dropping) a `Value::list` chain nested that deep is its own,
    /// unrelated native-stack risk — `Value` has no custom `Drop` impl, so
    /// the compiler-generated recursive drop glue walks the same chain a
    /// naive `to_str` would (empirically, SIGABRT between depth 3500 and 4000
    /// on a 2 MiB thread for construction+drop alone, independent of any
    /// operation performed on the value). That is a separate, genuinely
    /// unbounded-depth concern in `Value`'s representation itself, not in
    /// the core's iterative logic, and this test does not cover it.
    #[test]
    fn deeply_nested_lpop_survives_and_is_correct() {
        const DEPTH: usize = 2_000;
        // `DEPTH + 1` levels of `[list $v]` around a scalar leaf, so the path
        // of `DEPTH + 1` zeros bottoms out at the leaf.
        let mut whole = Value::string("leaf");
        for _ in 0..=DEPTH {
            whole = Value::list(vec![whole]);
        }
        let indices: Vec<Value> = (0..=DEPTH).map(|_| Value::string("0")).collect();
        let (removed, rest) = lpop(&whole, &indices).expect("the lpop core survives and succeeds");
        assert_eq!(&*removed.to_str(), "leaf");
        // The outermost shape (one element) is preserved; only the
        // innermost slot the path bottomed out at was actually emptied.
        assert_eq!(rest.as_list().expect("a list").len(), 1);
    }

    /// A moderately nested `lpop` index path (well within realistic use) is
    /// byte-for-byte unaffected by the shared core.
    #[test]
    fn moderately_nested_lpop_matches_previous_behavior() {
        let items = Value::list(vec![
            Value::list(vec![Value::int(1), Value::int(2)]),
            Value::list(vec![Value::int(3), Value::int(4)]),
        ]);
        let (removed, rest) = lpop(&items, &[Value::string("1"), Value::string("0")]).unwrap();
        assert_eq!(&*removed.to_str(), "3");
        assert_eq!(&*rest.to_str(), "{1 2} 4");

        // Single-level removal.
        let flat = Value::list(vec![Value::int(1), Value::int(2), Value::int(3)]);
        let (removed, rest) = lpop(&flat, &[Value::string("1")]).unwrap();
        assert_eq!(&*removed.to_str(), "2");
        assert_eq!(&*rest.to_str(), "1 3");

        // A non-integer index is still a "bad index" error.
        assert!(lpop(&flat, &[Value::string("bogus")]).is_err());
        // An in-form but out-of-bounds index is still "out of range".
        assert!(lpop(&flat, &[Value::string("10")]).is_err());
    }
}
