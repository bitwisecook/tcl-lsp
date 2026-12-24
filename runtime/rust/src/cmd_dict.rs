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

//! The `dict` ensemble — `create`/`get`/`getdef`/`set`/`replace`/
//! `remove`/`exists`/`unset`/`size`/`keys`/`values`/`merge`/`filter`/`for`/
//! `map`/`update`/`with`/`append`/`lappend`/`incr`/`info`, over the
//! [`crate::dict`] value type.
//!
//! `dict set`/`unset`/`update`/`with` mutate a dict **variable** (copy-on-write,
//! like `lappend`); the rest read dict **values**. `get`/`exists`/`getdef` take
//! a key *path* (nested dicts); `keys`/`values`/`filter` glob-filter.
//!
//! See `list.rs` for the module-level `not_unsafe_ptr_arg_deref` rationale.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::dict;
use crate::frame::VarError;
use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::{self, TclObj};
use crate::parse;

/// Register the `dict` ensemble and its separately callable implementations.
pub fn install(interp: &mut Interp) {
    macro_rules! member {
        ($name:literal) => {
            interp.register_builtin(
                concat!("::tcl::dict::", $name).as_bytes(),
                |interp, argv| member_op(interp, argv, $name),
            );
        };
    }
    member!("append");
    member!("create");
    member!("exists");
    member!("filter");
    member!("for");
    member!("get");
    member!("getdef");
    member!("getwithdefault");
    member!("incr");
    member!("info");
    member!("keys");
    member!("lappend");
    member!("map");
    member!("merge");
    member!("remove");
    member!("replace");
    member!("set");
    member!("size");
    member!("unset");
    member!("update");
    member!("values");
    member!("with");

    let ns = interp.ensure_global_namespace(b"::tcl::dict");
    let cfg = crate::ensemble::EnsembleConfig {
        ns,
        map: None,
        subcommands: None,
        prefixes: true,
        parameters: Vec::new(),
        unknown: Vec::new(),
    };
    interp.register_shipped_ensemble(b"dict", cfg, "dict", |cfg, release| {
        cfg.map = Some(
            tcl_registry::commands::tcl::dict_ensemble_map(release)
                .iter()
                .map(|&(sub, target)| (sub.as_bytes().to_vec(), vec![target.as_bytes().to_vec()]))
                .collect(),
        );
    });
}

fn member_op(interp: &mut Interp, argv: &[*mut TclObj], sub: &str) -> Code {
    let usage = dict_usage_prefix(interp, argv);
    interp.with_suspended_ensemble_rewrite(|interp| dispatch_member(interp, argv, sub, &usage))
}

fn dispatch_member(interp: &mut Interp, argv: &[*mut TclObj], sub: &str, usage: &[u8]) -> Code {
    // Pure dict subcommands now live in the shared command core; the runtime is
    // a thin adapter. Variable-mutating subcommands fall through to the legacy
    // match below.
    let release = interp.runtime_version();
    let invoked = String::from_utf8_lossy(usage);
    if let Some(result) =
        tcl_cmd_core::dict::dispatch_canon(interp, &invoked, sub, &argv[1..], release)
    {
        return match result {
            Ok(v) => {
                interp.set_result(v);
                Code::Ok
            }
            // The shared core decodes through the *list* codec and reports
            // errors by message only. A dict value-parse failure has to be
            // re-worded to C's dict spelling and given its `-errorcode`, so
            // `catch … optsVar` sees `TCL VALUE DICTIONARY …` and not
            // `NONE` (dict-4.x) — exactly what the mutating path's
            // [`bad_dict`] already does from its own `DictError`.
            //
            // The read path (`size`/`info`/`get`/`keys`/`values`/`exists`/
            // `merge`/`filter`/`replace`/`remove`/`getdef`) reaches C's
            // parser only through here, so without the re-wording every
            // one of them would report the list noun.
            Err(e) => {
                let (message, portable_code) = e.into_parts();
                let msg = dict_worded(&message);
                match dict_parse_error_code(&msg) {
                    Some(code) => interp.error_with_code(msg.as_bytes(), code),
                    None => match portable_code {
                        Some(code) => interp.error_with_code(msg.as_bytes(), code.as_bytes()),
                        None => interp.set_error(msg.as_bytes()),
                    },
                }
            }
        };
    }
    // Only the loop members use compiled-body completion rules.
    let compiled = matches!(sub, "for" | "map" | "with" | "update")
        && interp.compiled_exception_words(argv).is_some()
        && interp.release_compiles_control(argv);
    // The local handlers take the original ensemble argument layout.
    let mut operands = Vec::with_capacity(argv.len() + 1);
    operands.push(argv[0]);
    operands.extend_from_slice(argv);
    let argv = operands.as_slice();
    match sub {
        "create" => create(interp, argv, usage),
        "get" => get(interp, argv, usage),
        "set" => set(interp, argv, usage),
        "exists" => exists(interp, argv, usage),
        "unset" => unset(interp, argv, usage),
        "size" => size(interp, argv, usage),
        "keys" => keys(interp, argv, usage),
        "values" => values(interp, argv, usage),
        "merge" => merge(interp, argv),
        "filter" => filter(interp, argv, usage),
        "for" => for_(interp, argv, usage, compiled),
        "map" => map(interp, argv, usage, compiled),
        "update" => update(interp, argv, usage, compiled),
        "with" => with(interp, argv, usage, compiled),
        "append" => append(interp, argv, usage),
        "lappend" => lappend(interp, argv, usage),
        "incr" => incr(interp, argv, usage),
        _ => unreachable!("registered dict implementation {sub}"),
    }
}

fn dict_usage_prefix(interp: &Interp, argv: &[*mut TclObj]) -> Vec<u8> {
    // The member supplies only its command name to Tcl_WrongNumArgs.
    // An alias can insert fixed operands after the ensemble records its rewrite.
    let Some(rewrite) = interp.ensemble_rewrite().filter(|usage| {
        usage.inserted == 1 && usage.source.len().checked_sub(usage.removed) == Some(argv.len() - 1)
    }) else {
        return obj_bytes(argv[0]);
    };
    let mut usage = Vec::new();
    for (index, word) in rewrite.prefix_words().enumerate() {
        if index != 0 {
            usage.push(b' ');
        }
        crate::list::append_list_element(&mut usage, &word, index == 0);
    }
    usage
}

fn dict_wrong_args(interp: &mut Interp, prefix: &[u8], suffix: &[u8]) -> Code {
    let mut usage = prefix.to_vec();
    usage.push(b' ');
    usage.extend_from_slice(suffix);
    interp.wrong_args(&usage)
}

fn mutation_wrong_args(interp: &mut Interp, prefix: &[u8], operands: &str) -> Code {
    let usage = tcl_cmd_core::dict::mutation_usage(interp.runtime_version(), operands);
    dict_wrong_args(interp, prefix, usage.as_bytes())
}

fn create(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    let rest = &argv[2..];
    if rest.len() % 2 != 0 {
        return dict_wrong_args(interp, usage, b"?key value ...?");
    }
    let pairs: Vec<(*mut TclObj, *mut TclObj)> =
        rest.chunks_exact(2).map(|c| (c[0], c[1])).collect();
    interp.set_result(dict::new_dict_obj(&pairs));
    Code::Ok
}

/// `dict get dictValue ?key?` — the value for `key`, or the whole dict if no key.
fn get(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 3 {
        let suffix = tcl_cmd_core::dict::get_usage(interp.runtime_version());
        return dict_wrong_args(interp, usage, suffix.as_bytes());
    }
    if argv.len() == 3 {
        interp.set_result(argv[2]); // whole dict
        return Code::Ok;
    }
    // Drill the key path: each key descends one nested dict (the value at each
    // step is owned by its parent, alive up the chain to `argv[2]`).
    let mut cur = argv[2];
    for &k in &argv[3..] {
        let key = obj_bytes(k);
        match dict::dict_get(cur, &key) {
            Ok(Some(v)) => cur = v,
            Ok(None) => return key_not_known(interp, &key),
            Err(e) => return bad_dict(interp, e),
        }
    }
    interp.set_result(cur);
    Code::Ok
}

/// `dict exists dictValue key`
fn exists(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 4 {
        return dict_wrong_args(interp, usage, b"dictionary key ?key ...?");
    }
    // Drill the key path; a missing key or a non-dict along the way → 0 (Tcl
    // `dict exists` reports false rather than erroring).
    let keys = &argv[3..];
    let mut cur = argv[2];
    for (i, &k) in keys.iter().enumerate() {
        let key = obj_bytes(k);
        match dict::dict_exists(cur, &key) {
            Ok(true) if i + 1 == keys.len() => {
                interp.set_result_bytes(b"1");
                return Code::Ok;
            }
            Ok(true) => match dict::dict_get(cur, &key) {
                Ok(Some(v)) => cur = v,
                _ => break,
            },
            _ => break,
        }
    }
    interp.set_result_bytes(b"0");
    Code::Ok
}

/// `dict size dictionary`
fn size(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() != 3 {
        return dict_wrong_args(interp, usage, b"dictionary");
    }
    match dict::dict_size(argv[2]) {
        Ok(n) => {
            interp.set_result(obj::new_wide_int_obj(n as i64));
            Code::Ok
        }
        Err(e) => bad_dict(interp, e),
    }
}

/// Glob-filter `items` by the optional pattern at `argv[3]` (`keys`/`values`
/// share this), setting the result to the matching list.
fn glob_filtered_result(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    items: Vec<*mut TclObj>,
) -> Code {
    let filtered: Vec<*mut TclObj> = match argv.get(3) {
        Some(&p) => {
            let pat = obj_bytes(p);
            let pat_s = String::from_utf8_lossy(&pat);
            items
                .into_iter()
                .filter(|&o| {
                    tcl_syntax::glob::string_match(&pat_s, &String::from_utf8_lossy(&obj_bytes(o)))
                })
                .collect()
        }
        None => items,
    };
    interp.set_result(crate::list::new_list_obj(&filtered));
    Code::Ok
}

/// `dict keys dictionary ?pattern?` — keys in insertion order, glob-filtered.
fn keys(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 3 || argv.len() > 4 {
        return dict_wrong_args(interp, usage, b"dictionary ?pattern?");
    }
    match dict::dict_keys(argv[2]) {
        Ok(ks) => glob_filtered_result(interp, argv, ks),
        Err(e) => bad_dict(interp, e),
    }
}

/// `dict values dictionary ?pattern?` — values in insertion order, glob-filtered.
fn values(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 3 || argv.len() > 4 {
        return dict_wrong_args(interp, usage, b"dictionary ?pattern?");
    }
    match dict::dict_pairs(argv[2]) {
        Ok(pairs) => {
            let vs: Vec<*mut TclObj> = pairs.iter().map(|&(_, v)| v).collect();
            glob_filtered_result(interp, argv, vs)
        }
        Err(e) => bad_dict(interp, e),
    }
}

/// `dict merge ?dictValue ...?` — left to right; later values win, first-seen
/// key position is kept.
fn merge(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let acc = dict::new_dict_obj(&[]); // rc 0
    unsafe { obj::incr_ref_count(acc) }; // own it while building
    for &d in &argv[2..] {
        let pairs = match dict::dict_pairs(d) {
            Ok(p) => p,
            Err(e) => {
                unsafe { obj::decr_ref_count(acc) };
                return bad_dict(interp, e);
            }
        };
        for (k, v) in pairs {
            // acc is unshared (we hold the only ref) → in-place set is sound.
            if let Err(e) = dict::dict_set(acc, k, v) {
                unsafe { obj::decr_ref_count(acc) };
                return bad_dict(interp, e);
            }
        }
    }
    interp.set_result(acc); // retains acc into the result
    unsafe { obj::decr_ref_count(acc) }; // drop our build-time ref
    Code::Ok
}

/// Copy `src`'s pairs into a fresh owned dict (rc 1, caller balances) for
/// in-place mutation. `None` (after stamping `bad_dict`) on a malformed dict.
fn copy_dict(interp: &mut Interp, src: *mut TclObj) -> Option<*mut TclObj> {
    let pairs = match dict::dict_pairs(src) {
        Ok(p) => p,
        Err(e) => {
            bad_dict(interp, e);
            return None;
        }
    };
    let acc = dict::new_dict_obj(&[]);
    unsafe { obj::incr_ref_count(acc) };
    for (k, v) in pairs {
        let _ = dict::dict_set(acc, k, v);
    }
    Some(acc)
}

/// `dict filter dictionary key|value ?globPattern ...?` (glob forms) or
/// `dict filter dictionary script {keyVar valueVar} body` (predicate form):
/// the entries kept, as a new dict.
fn filter(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    // Only the `script` filter type reaches here: the shared core
    // (`tcl_cmd_core::dict`) handles `key`/`value` (pure glob), the bad-filterType
    // error, and the missing-filterType arg error, so `dispatch_canon` returns
    // `None` only for `script`. `argv` is therefore `[string filter dict script
    // …]` (≥ 4). Error order matches the original: the dict is parsed before the
    // script-form arg-count check.
    let pairs = match dict::dict_pairs(argv[2]) {
        Ok(p) => p,
        Err(e) => return bad_dict(interp, e),
    };
    if argv.len() != 6 {
        return dict_wrong_args(
            interp,
            usage,
            b"dictionary script {keyVarName valueVarName} filterScript",
        );
    }
    // The two variable names are parsed as a *list*: a malformed list surfaces
    // the list parse error verbatim (dict-17.20), then a count other than two is
    // the dict-filter syntax error (dict-17.19).
    let vars = match crate::parse::split_list(&obj_bytes(argv[4])) {
        Ok(v) => v,
        Err(e) => return interp.set_error(e.message()),
    };
    if vars.len() != 2 {
        return interp.error_with_code(
            b"must have exactly two variable names",
            b"TCL SYNTAX dict filter",
        );
    }
    let mut kept: Vec<(*mut TclObj, *mut TclObj)> = Vec::new();
    for (k, v) in pairs {
        if interp.var_set(&vars[0], k).is_err() || interp.var_set(&vars[1], v).is_err() {
            return interp.set_error(b"couldn't set dict filter variable");
        }
        // The body's completion code drives the loop (C's `DictFilterCmd` script
        // case): OK ⇒ keep iff its result is true; CONTINUE ⇒ skip; BREAK ⇒ stop,
        // return what's kept; ERROR / RETURN / other ⇒ propagate.
        match crate::cmd_coro::without_yield(|| interp.eval_compiled_control_body(argv[5], false)) {
            Code::Ok => {
                // The body result is coerced with the interpreter's canonical
                // Tcl boolean parser (the one `if`/`while`/`expr` use), so a
                // numeric false like `0x0`/`0.0` drops the pair and a
                // non-boolean result raises `expected boolean value` — matching
                // C's `Tcl_GetBooleanFromObj` rather than a loose string test.
                match dict_filter_bool(interp.get_obj_result()) {
                    Ok(true) => kept.push((k, v)),
                    Ok(false) => {}
                    Err(e) => return interp.error_with_code(&e.message, e.code),
                }
            }
            Code::Continue => {}
            Code::Break => break,
            Code::Error => {
                interp.append_frame_line(b"\"dict filter\" script");
                interp.clear_error_logged();
                return Code::Error;
            }
            other => return other,
        }
    }
    interp.set_result(dict::new_dict_obj(&kept));
    Code::Ok
}

/// Coerce a `dict filter … script` body result to a boolean like C's
/// `Tcl_GetBooleanFromObj` — the runtime's one typed-read owner, so this
/// accepts exactly what `if` and `expr` do, and refuses with the same
/// message and `-errorcode` (tclsh: `TCL VALUE NUMBER` for a non-boolean).
fn dict_filter_bool(o: *mut TclObj) -> Result<bool, crate::typed_value::TypedError> {
    crate::typed_value::boolean(o)
}

// variable-mutating subcommands (copy-on-write)

/// The dict object to mutate for `dictVar`: the variable's (mutated in place if
/// unshared), a COW copy, or a fresh empty dict. Returns `(obj, is_new)`.
/// Read the dict-variable `name`, splitting an `arr(elem)` reference so a dict
/// command can mutate an array element (and pick up a TIP 508 array default).
fn dict_var_get(interp: &Interp, name: &[u8]) -> Option<*mut TclObj> {
    let (base, elem) = crate::frame::split_array_ref(name);
    match elem {
        Some(k) => interp.var_get_elem(&base, &k),
        None => interp.var_get(&base),
    }
}

/// Write the dict-variable `name`, splitting an `arr(elem)` reference.
fn dict_var_set(interp: &mut Interp, name: &[u8], obj: *mut TclObj) -> Result<(), VarError> {
    let (base, elem) = crate::frame::split_array_ref(name);
    match elem {
        Some(k) => interp.var_set_elem(&base, &k, obj),
        None => interp.var_set(&base, obj),
    }
}

fn working_dict(interp: &mut Interp, name: &[u8]) -> Result<(*mut TclObj, bool), Code> {
    // A constant cannot be the target of a mutating dict op; reject before the
    // in-place update would bypass the store-time check.
    if let Some(c) = interp.const_write_check(name) {
        return Err(c);
    }
    Ok(match dict_var_get(interp, name) {
        None => (dict::new_dict_obj(&[]), true),
        Some(o) if obj::is_shared(o) => (obj::duplicate(o), true),
        Some(o) => (o, false),
    })
}

/// Store a freshly built dict back into `dictVar` (when `is_new`) and set it as
/// the result.
fn store_dict(interp: &mut Interp, name: &[u8], target: *mut TclObj, is_new: bool) -> Code {
    if is_new && dict_var_set(interp, name, target).is_err() {
        drop_fresh(target);
        return cant_set(interp, name);
    }
    interp.set_result(target);
    Code::Ok
}

/// `dict append dictVarName key ?value ...?` — string-append to the key's value.
fn append(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 4 {
        return mutation_wrong_args(interp, usage, "key ?value ...?");
    }
    let name = obj_bytes(argv[2]);
    let key = argv[3];
    let (target, is_new) = match working_dict(interp, &name) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let mut buf = match dict::dict_get(target, &obj_bytes(key)) {
        Ok(Some(v)) => obj_bytes(v),
        _ => Vec::new(),
    };
    for &s in &argv[4..] {
        buf.extend_from_slice(&obj_bytes(s));
    }
    let val = crate::interp::new_string(&buf); // rc 0; dict_set retains
    if let Err(e) = dict::dict_set(target, key, val) {
        drop_fresh(val);
        if is_new {
            drop_fresh(target);
        }
        return bad_dict(interp, e);
    }
    store_dict(interp, &name, target, is_new)
}

/// `dict lappend dictVarName key ?value ...?` — list-append to the key's value.
fn lappend(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 4 {
        return mutation_wrong_args(interp, usage, "key ?value ...?");
    }
    let name = obj_bytes(argv[2]);
    let key = argv[3];
    let (target, is_new) = match working_dict(interp, &name) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let mut elems: Vec<*mut TclObj> = match dict::dict_get(target, &obj_bytes(key)) {
        Ok(Some(v)) => match crate::list::list_elements(v) {
            Ok(e) => e,
            // The existing value must be a valid list (e.g. `{` is not).
            Err(e) => {
                if is_new {
                    drop_fresh(target);
                }
                return interp.set_error(e.message());
            }
        },
        _ => Vec::new(),
    };
    elems.extend_from_slice(&argv[4..]);
    let val = crate::list::new_list_obj(&elems); // rc 0; dict_set retains
    if let Err(e) = dict::dict_set(target, key, val) {
        drop_fresh(val);
        if is_new {
            drop_fresh(target);
        }
        return bad_dict(interp, e);
    }
    store_dict(interp, &name, target, is_new)
}

/// `dict incr dictVarName key ?increment?` — integer-add to the key's value.
///
/// Both the stored value and the increment are read through the shared
/// bignum-aware `int_add` seam (the one scalar `incr` uses), so a radix literal
/// such as `0x10` is accepted and a sum past `i64::MAX` widens to a bignum
/// instead of wrapping — matching C's `TclIncrObj` rather than a decimal-only
/// `wrapping_add`.
fn incr(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 4 || argv.len() > 5 {
        return mutation_wrong_args(interp, usage, "key ?increment?");
    }
    let name = obj_bytes(argv[2]);
    let key = argv[3];
    let (target, is_new) = match working_dict(interp, &name) {
        Ok(x) => x,
        Err(c) => return c,
    };
    // Current value object (borrowed from `target`), or `None` when the key is
    // absent — the seam then treats it as 0, as C's `dict incr` does.
    let cur = match dict::dict_get(target, &obj_bytes(key)) {
        Ok(Some(v)) => Some(v),
        _ => None,
    };
    // Coercion order matches C: an existing value goes through `TclIncrObj`
    // (current value, then increment); a new key only checks the increment is
    // an integer of any size.
    let checked = match cur {
        Some(cur) => crate::typed_value::incr_operands(Some(cur), argv.get(4).copied()),
        None => argv
            .get(4)
            .copied()
            .map_or(Ok(()), crate::typed_value::integer)
            .map_err(|error| (error, false)),
    };
    if let Err((error, is_increment)) = checked {
        if is_new {
            drop_fresh(target);
        }
        return interp.report_incr_refusal(&error, is_increment);
    }
    let one = obj::new_wide_int_obj(1);
    let amount = if argv.len() == 5 { argv[4] } else { one };
    let sum = tcl_syntax::value::ValueOps::int_add(interp, cur.as_ref(), &amount);
    drop_fresh(one); // the transient `1` (used or not) is no longer needed
    let sum = match sum {
        Ok(s) => s, // rc 0
        Err(e) => {
            if is_new {
                drop_fresh(target);
            }
            return interp.report_cmd_error(e.into());
        }
    };
    if let Err(e) = dict::dict_set(target, key, sum) {
        drop_fresh(sum);
        if is_new {
            drop_fresh(target);
        }
        return bad_dict(interp, e);
    }
    store_dict(interp, &name, target, is_new)
}

/// `dict set dictVarName key ?key ...? value` — set the value at a (possibly
/// nested) key path in the dict held by the variable, creating intermediate
/// dicts along the path as needed.
fn set(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 5 {
        return mutation_wrong_args(interp, usage, "key ?key ...? value");
    }
    let name = obj_bytes(argv[2]);
    let keys = &argv[3..argv.len() - 1];
    let value = argv[argv.len() - 1];
    if let Some(c) = interp.const_write_check(&name) {
        return c;
    }
    let (target, is_new) = match dict_var_get(interp, &name) {
        None => (dict::new_dict_obj(&[]), true),
        Some(o) if obj::is_shared(o) => (obj::duplicate(o), true),
        Some(o) => (o, false),
    };
    if let Err(e) = dict_path_set(target, keys, value) {
        if is_new {
            drop_fresh(target);
        }
        return bad_dict(interp, e);
    }
    if is_new && dict_var_set(interp, &name, target).is_err() {
        drop_fresh(target);
        return cant_set(interp, &name);
    }
    interp.set_result(target);
    Code::Ok
}

/// One level of a `dict_path_set`/`dict_path_unset` descent, in the order the
/// iterative rewrite (below) needs to unwind it: the parent dict, the key
/// this level's `sub` sits under in that parent, `sub` itself, and whether
/// `sub` was freshly duplicated/created (so an aborted path knows whether it
/// owns `sub` and must free it, vs. `sub` being a borrow already owned by its
/// parent).
type DictPathLevel = (*mut TclObj, *mut TclObj, *mut TclObj, bool);

/// Drop every freshly duplicated/created sub-dict still in `chain` that has
/// not yet been re-bound into its parent, after a multi-segment `dict
/// set`/`dict unset` path failed partway through. The iterative form of the
/// original recursive `dict_path_set`/`dict_path_unset`'s per-frame
/// `if sub_fresh { drop_fresh(sub) }` unwind on the way back out of a failed
/// recursive call — same bookkeeping, expressed over an
/// explicit stack instead of the native call stack.
fn unwind_fresh_chain(chain: &[DictPathLevel]) {
    for &(_, _, sub, fresh) in chain {
        if fresh {
            drop_fresh(sub);
        }
    }
}

/// Set `value` at the key path `keys` (len ≥ 1) within the **unshared** dict
/// `dict`, descending through (and copy-on-write replacing) intermediate
/// sub-dicts, creating empty ones for missing path segments.
///
/// Iterative, not recursive: `dict set d {*}[lrepeat N k] v` makes
/// `keys.len()` — and so the native recursion depth a recursive
/// implementation would cost — trivially attacker-controlled via `{*}`
/// argument expansion. A recursive descend-then-rebind shape (one Rust
/// stack-frame group per key segment) has no depth cap, so pathologically
/// deep input could abort the process with an uncatchable native-stack
/// overflow. The explicit loop + stack here removes the recursion (and so
/// the whole crash class) rather than merely bounding it, so there is no
/// `MAX_X_DEPTH` to calibrate: an arbitrarily long path just does more work
/// (heap-bounded, like any other `Vec`-backed loop), not more native stack.
fn dict_path_set(
    dict: *mut TclObj,
    keys: &[*mut TclObj],
    value: *mut TclObj,
) -> Result<(), dict::DictError> {
    if let [last] = keys {
        return dict::dict_set(dict, *last, value);
    }
    // Descend through every intermediate key segment, recording each level
    // (the sub-dict for `head`: an unshared one we can mutate — copy a shared
    // one, create an empty one for a missing segment) so the loop below can
    // walk back up and re-bind the (possibly modified) chain into its parents,
    // or unwind it cleanly on failure.
    let mut chain: Vec<DictPathLevel> = Vec::with_capacity(keys.len() - 1);
    let mut cur = dict;
    for &head in &keys[..keys.len() - 1] {
        let got = match dict::dict_get(cur, &obj_bytes(head)) {
            Ok(g) => g,
            Err(e) => {
                unwind_fresh_chain(&chain);
                return Err(e);
            }
        };
        let (sub, sub_fresh) = match got {
            Some(s) if !obj::is_shared(s) => (s, false),
            Some(s) => (obj::duplicate(s), true),    // rc 0
            None => (dict::new_dict_obj(&[]), true), // rc 0
        };
        chain.push((cur, head, sub, sub_fresh));
        cur = sub;
    }
    let last = *keys
        .last()
        .expect("keys is non-empty: the [last] case above handles len 1");
    if let Err(e) = dict::dict_set(cur, last, value) {
        // A freshly duplicated/created `sub` (rc 0) at any level is only
        // retained once re-bound into its parent below; nothing in `chain` has
        // been re-bound yet, so unwind all of it.
        unwind_fresh_chain(&chain);
        return Err(e);
    }
    // Walk back up, re-binding each (possibly modified) sub-dict into its
    // parent. This is required even when a level was mutated in place: it
    // invalidates the parent's string rep so the nested change is visible up
    // the chain.
    let mut sub_result = cur;
    while let Some((parent, head, sub, fresh)) = chain.pop() {
        debug_assert!(core::ptr::eq(sub, sub_result));
        if let Err(e) = dict::dict_set(parent, head, sub_result) {
            // Effectively unreachable: `parent` was already proven a valid
            // dict by the `dict_get` above that produced `sub`, and nothing
            // between then and now could have changed that. Handled anyway,
            // strictly more leak-safe than leaving `sub_result` dangling.
            if fresh {
                drop_fresh(sub_result);
            }
            unwind_fresh_chain(&chain);
            return Err(e);
        }
        sub_result = parent;
    }
    Ok(())
}

/// `dict unset dictVarName key ?key ...?` — remove the value at a (possibly
/// nested) key path from the dict held by the variable.
fn unset(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8]) -> Code {
    if argv.len() < 4 {
        return mutation_wrong_args(interp, usage, "key ?key ...?");
    }
    let name = obj_bytes(argv[2]);
    let keys = &argv[3..];

    if let Some(c) = interp.const_write_check(&name) {
        return c;
    }
    let (target, is_new) = match dict_var_get(interp, &name) {
        None => (dict::new_dict_obj(&[]), true),
        Some(o) if obj::is_shared(o) => (obj::duplicate(o), true),
        Some(o) => (o, false),
    };
    match dict_path_unset(target, keys) {
        Ok(()) => {}
        Err(PathErr::KeyMissing(k)) => {
            if is_new {
                drop_fresh(target);
            }
            return key_not_known(interp, &k);
        }
        Err(PathErr::Bad(e)) => {
            if is_new {
                drop_fresh(target);
            }
            return bad_dict(interp, e);
        }
    }
    if is_new && dict_var_set(interp, &name, target).is_err() {
        drop_fresh(target);
        return cant_set(interp, &name);
    }
    interp.set_result(target);
    Code::Ok
}

/// A `dict_path_unset` failure: a malformed dict on the path, or a missing
/// intermediate path segment (`key "X" not known in dictionary`).
enum PathErr {
    Bad(dict::DictError),
    KeyMissing(Vec<u8>),
}

/// Remove the value at the key path `keys` (len ≥ 1) within the **unshared**
/// dict `dict`, descending through (and re-binding) intermediate sub-dicts. A
/// missing intermediate segment errors; a missing final key is a no-op.
///
/// Iterative, not recursive — see [`dict_path_set`]'s doc comment: the same
/// `{*}`-expansion-controlled path length would make a recursive form (one
/// Rust stack-frame group per key segment) capable of an uncatchable
/// native-stack overflow on deep/adversarial input, and the same
/// descend-then-rebind loop + stack removes that recursion entirely rather
/// than bounding it.
fn dict_path_unset(dict: *mut TclObj, keys: &[*mut TclObj]) -> Result<(), PathErr> {
    if let [last] = keys {
        dict::dict_unset(dict, &obj_bytes(*last)).map_err(PathErr::Bad)?;
        return Ok(());
    }
    let mut chain: Vec<DictPathLevel> = Vec::with_capacity(keys.len() - 1);
    let mut cur = dict;
    for &head in &keys[..keys.len() - 1] {
        let got = match dict::dict_get(cur, &obj_bytes(head)) {
            Ok(g) => g,
            Err(e) => {
                unwind_fresh_chain(&chain);
                return Err(PathErr::Bad(e));
            }
        };
        let (sub, sub_fresh) = match got {
            Some(s) if !obj::is_shared(s) => (s, false),
            Some(s) => (obj::duplicate(s), true), // rc 0
            None => {
                unwind_fresh_chain(&chain);
                return Err(PathErr::KeyMissing(obj_bytes(head)));
            }
        };
        chain.push((cur, head, sub, sub_fresh));
        cur = sub;
    }
    let last = *keys
        .last()
        .expect("keys is non-empty: the [last] case above handles len 1");
    // Drop a freshly duplicated `sub` still in `chain` if this (or the descent
    // above) errors before the re-bind loop below retains it.
    if let Err(e) = dict::dict_unset(cur, &obj_bytes(last)) {
        unwind_fresh_chain(&chain);
        return Err(PathErr::Bad(e));
    }
    let mut sub_result = cur;
    while let Some((parent, head, sub, fresh)) = chain.pop() {
        debug_assert!(core::ptr::eq(sub, sub_result));
        if let Err(e) = dict::dict_set(parent, head, sub_result) {
            if fresh {
                drop_fresh(sub_result);
            }
            unwind_fresh_chain(&chain);
            return Err(PathErr::Bad(e));
        }
        sub_result = parent;
    }
    Ok(())
}

// iteration

/// `dict for {keyVar valueVar} dictValue body` — iterate in insertion order,
/// evaluating `body` in the current scope with the loop vars set.
fn for_(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8], compiled: bool) -> Code {
    use tcl_runtime_api::completion_options::ControlOptionPolicy;

    if argv.len() != 5 {
        let suffix = tcl_cmd_core::dict::for_usage(interp.runtime_version());
        return dict_wrong_args(interp, usage, suffix.as_bytes());
    }
    let var_spec = obj_bytes(argv[2]);
    let vars = match parse::split_list(&var_spec) {
        Ok(v) => v,
        Err(e) => return interp.set_error(e.message()),
    };
    if vars.len() != 2 {
        return interp.set_error(b"must have exactly two variable names");
    }
    let (kvar, vvar) = (vars[0].clone(), vars[1].clone());
    let pairs = match dict::dict_pairs(argv[3]) {
        Ok(p) => p,
        Err(e) => return bad_dict(interp, e),
    };

    let policy = ControlOptionPolicy::FRESH_SETTLED;
    interp.begin_control_options(policy);
    for (k, v) in pairs {
        interp.begin_control_options(policy);
        if interp.var_set(&kvar, k).is_err() {
            return cant_set(interp, &kvar);
        }
        if interp.var_set(&vvar, v).is_err() {
            return cant_set(interp, &vvar);
        }
        match interp.eval_compiled_control_body(argv[4], compiled) {
            Code::Ok | Code::Continue => {}
            Code::Break => break,
            Code::Error => {
                if !compiled {
                    interp.append_body_frame(b"dict for");
                }
                return Code::Error;
            }
            other => return other, // Return propagates (result already set)
        }
    }
    interp.set_result_bytes(b"");
    interp.settle_control_options(policy, Code::Ok);
    Code::Ok
}

/// `dict map {keyVar valueVar} dictValue body` — like `dict for`, but each
/// iteration's body result becomes the new value for that key; returns the
/// transformed dict. `continue` drops the key; `break` gives what is
/// collected so far where the release compiles the command, and else nothing.
fn map(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8], compiled: bool) -> Code {
    use tcl_runtime_api::completion_options::ControlOptionPolicy;

    if argv.len() != 5 {
        let suffix = tcl_cmd_core::dict::for_usage(interp.runtime_version());
        return dict_wrong_args(interp, usage, suffix.as_bytes());
    }
    let vars = match parse::split_list(&obj_bytes(argv[2])) {
        Ok(v) => v,
        Err(e) => return interp.set_error(e.message()),
    };
    if vars.len() != 2 {
        return interp.set_error(b"must have exactly two variable names");
    }
    let pairs = match dict::dict_pairs(argv[3]) {
        Ok(p) => p,
        Err(e) => return bad_dict(interp, e),
    };
    let acc = dict::new_dict_obj(&[]);
    unsafe { obj::incr_ref_count(acc) };
    let policy = ControlOptionPolicy::FRESH_FORWARDED;
    interp.begin_control_options(policy);
    for (k, v) in pairs {
        interp.begin_control_options(policy);
        if interp.var_set(&vars[0], k).is_err() || interp.var_set(&vars[1], v).is_err() {
            unsafe { obj::decr_ref_count(acc) };
            return cant_set(interp, &vars[0]);
        }
        match interp.eval_compiled_control_body(argv[4], compiled) {
            // The key is what the body left in its variable.
            Code::Ok => {
                let value = interp.get_obj_result();
                unsafe { obj::incr_ref_count(value) };
                let key = interp.read_variable(&vars[0]);
                if let Ok(key) = key {
                    let _ = dict::dict_set(acc, key, value);
                }
                unsafe { obj::decr_ref_count(value) };
                if let Err(code) = key {
                    unsafe { obj::decr_ref_count(acc) };
                    return code;
                }
            }
            Code::Continue => {}
            Code::Break if compiled => break,
            Code::Break => {
                unsafe { obj::decr_ref_count(acc) };
                interp.set_result_bytes(b"");
                interp.settle_control_options(policy, Code::Ok);
                return Code::Ok;
            }
            Code::Error => {
                unsafe { obj::decr_ref_count(acc) };
                if !compiled {
                    interp.append_body_frame(b"dict map");
                }
                return Code::Error;
            }
            other => {
                unsafe { obj::decr_ref_count(acc) };
                return other;
            }
        }
    }
    interp.set_result(acc);
    unsafe { obj::decr_ref_count(acc) };
    interp.settle_control_options(policy, Code::Ok);
    Code::Ok
}

/// `dict update dictVar key var ?key var ...? body` — link each key's value to
/// a local var, run body, then write the (possibly changed/unset) vars back
/// into the dict variable. The body's completion is the result.
fn update(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8], compiled: bool) -> Code {
    // [dict, update, dictVar, k, v, k, v, …, body]: at least one pair + body.
    if argv.len() < 6 || argv.len() % 2 != 0 {
        return dict_wrong_args(
            interp,
            usage,
            b"dictVarName key varName ?key varName ...? script",
        );
    }
    let dict_var = obj_bytes(argv[2]);
    let body_obj = argv[argv.len() - 1];
    let pairs_args = &argv[3..argv.len() - 1];

    let Some(d) = dict_var_get(interp, &dict_var) else {
        return no_such_var(interp, &dict_var);
    };
    // Link phase: set each local to its key's value (or unset if absent).
    for c in pairs_args.chunks_exact(2) {
        let key = obj_bytes(c[0]);
        let var = obj_bytes(c[1]);
        match dict::dict_get(d, &key) {
            Ok(Some(val)) => {
                if interp.var_set(&var, val).is_err() {
                    return cant_set(interp, &var);
                }
            }
            Ok(None) => {
                if interp.store_escapes(&var) {
                    return interp.confined_unset_error(&var);
                }
                interp.var_unset(&var);
            }
            Err(e) => return bad_dict(interp, e),
        }
    }

    let code = interp.eval_compiled_control_body(body_obj, compiled);
    finish_body(interp, "update", compiled, code, |interp| {
        // Re-read the dict (the body may have replaced it), then apply each
        // local var (set if it exists, drop the key if it was unset).
        let Some(cur) = dict_var_get(interp, &dict_var) else {
            return Code::Ok;
        };
        let Some(acc) = copy_dict(interp, cur) else {
            return Code::Error;
        };
        for c in pairs_args.chunks_exact(2) {
            match dict_var_get(interp, &obj_bytes(c[1])) {
                Some(val) => {
                    let _ = dict::dict_set(acc, c[0], val);
                }
                None => {
                    let _ = dict::dict_unset(acc, &obj_bytes(c[0]));
                }
            }
        }
        let stored = dict_var_set(interp, &dict_var, acc);
        unsafe { obj::decr_ref_count(acc) };
        if stored.is_err() {
            return cant_set(interp, &dict_var);
        }
        Code::Ok
    })
}

/// Complete a `dict update` or `dict with` whose body gave `code`: the
/// variables are written back however the body ended, and an error in that
/// replaces the body's outcome but keeps the trace of an error in the body.
fn finish_body(
    interp: &mut Interp,
    subcommand: &str,
    compiled: bool,
    code: Code,
    write_back: impl FnOnce(&mut Interp) -> Code,
) -> Code {
    let mut trace = None;
    if code == Code::Error {
        if !compiled {
            interp.append_frame_noline(format!("body of \"dict {subcommand}\"").as_bytes());
        }
        trace = interp.error_trace();
    }
    if write_back(interp) == Code::Ok {
        return code;
    }
    interp.keep_error_trace(trace);
    Code::Error
}

/// `dict with dictVarName ?key ...? script` — map every key of the (sub-)dict to a
/// local var, run body, write the vars back. Supports a leading key path.
fn with(interp: &mut Interp, argv: &[*mut TclObj], usage: &[u8], compiled: bool) -> Code {
    if argv.len() < 4 {
        return dict_wrong_args(interp, usage, b"dictVarName ?key ...? script");
    }
    let dict_var = obj_bytes(argv[2]);
    let body_obj = argv[argv.len() - 1];
    let path = &argv[3..argv.len() - 1];

    let Some(d) = dict_var_get(interp, &dict_var) else {
        return no_such_var(interp, &dict_var);
    };
    // Navigate the optional key path to the sub-dict.
    let mut sub = d;
    for &k in path {
        match dict::dict_get(sub, &obj_bytes(k)) {
            Ok(Some(v)) => sub = v,
            Ok(None) => return key_not_known(interp, &obj_bytes(k)),
            Err(e) => return bad_dict(interp, e),
        }
    }
    let pairs = match dict::dict_pairs(sub) {
        Ok(p) => p,
        Err(e) => return bad_dict(interp, e),
    };
    // Map every key to a local var.
    let keys: Vec<Vec<u8>> = pairs.iter().map(|&(k, _)| obj_bytes(k)).collect();
    for (k, v) in &pairs {
        if interp.var_set(&obj_bytes(*k), *v).is_err() {
            return cant_set(interp, &obj_bytes(*k));
        }
    }

    let code = interp.eval_compiled_control_body(body_obj, compiled);
    finish_body(interp, "with", compiled, code, |interp| {
        // Write-back: rebuild the (sub-)dict at the key path from the mapped locals,
        // then store it back through the path. The body may have replaced the dict,
        // so re-read it; if the path no longer resolves, skip the write-back.
        if let Some(cur) = dict_var_get(interp, &dict_var) {
            // A malformed current/sub dict is a write-back error, not a silent
            // skip (the `copy_dict` call has already set the result).
            let Some(acc) = copy_dict(interp, cur) else {
                return Code::Error;
            };
            // Navigate `acc` to the sub-dict at `path`.
            let mut sub_src = acc;
            let mut reached = true;
            for &k in path {
                match dict::dict_get(sub_src, &obj_bytes(k)) {
                    Ok(Some(v)) => sub_src = v,
                    _ => {
                        reached = false;
                        break;
                    }
                }
            }
            if reached {
                let Some(newsub) = copy_dict(interp, sub_src) else {
                    unsafe { obj::decr_ref_count(acc) };
                    return Code::Error;
                };
                for key in &keys {
                    let kobj = crate::interp::new_string(key);
                    unsafe { obj::incr_ref_count(kobj) };
                    match interp.var_get(key) {
                        Some(val) => {
                            let _ = dict::dict_set(newsub, kobj, val);
                        }
                        None => {
                            let _ = dict::dict_unset(newsub, key);
                        }
                    }
                    unsafe { obj::decr_ref_count(kobj) };
                }
                // The rebuilt sub is the whole dict (no path) or is set back
                // at the path within `acc`.
                let store = if path.is_empty() {
                    newsub
                } else {
                    let _ = dict_path_set(acc, path, newsub);
                    acc
                };
                if dict_var_set(interp, &dict_var, store).is_err() {
                    unsafe {
                        obj::decr_ref_count(newsub);
                        obj::decr_ref_count(acc);
                    }
                    return cant_set(interp, &dict_var);
                }
                unsafe { obj::decr_ref_count(newsub) };
            }
            unsafe { obj::decr_ref_count(acc) };
        }
        Code::Ok
    })
}

// helpers

/// Re-word a *list*-parse failure as the **dict** failure C reports.
///
/// `SetDictFromAny` (tclDictObj.c) hands `FindElement` the type strings
/// `dict`/`DICTIONARY`, so the same malformed input `llength` calls a
/// `list element …` problem, `dict size` calls a `dict element …` one. The
/// shared command core decodes dicts with the list codec, so its message
/// arrives list-worded and has to be translated here.
///
/// Anything already dict-specific (`missing value to go with key`) or not a
/// parse failure at all (`wrong # args`, a missing key) passes through
/// untouched.
fn dict_worded(msg: &str) -> String {
    tcl_cmd_core::dict::worded_parse_error(msg)
}

/// The C `-errorcode` for a dict string-parse failure, keyed off the message the
/// shared `tcl-cmd-core` core produced (which carries no code of its own). The
/// message set mirrors [`bad_dict`] / C's `SetDictFromAny`.
fn dict_parse_error_code(msg: &str) -> Option<&'static [u8]> {
    if msg == "missing value to go with key" {
        Some(b"TCL VALUE DICTIONARY")
    } else if msg.starts_with("dict element in braces followed by")
        || msg.starts_with("dict element in quotes followed by")
    {
        Some(b"TCL VALUE DICTIONARY JUNK")
    } else if msg == "unmatched open brace in dict" {
        Some(b"TCL VALUE DICTIONARY BRACE")
    } else if msg == "unmatched open quote in dict" {
        Some(b"TCL VALUE DICTIONARY QUOTE")
    } else {
        None
    }
}

/// Map a dict string-parse failure to its C-faithful message + `-errorcode`
/// (`SetDictFromAny`/`FindElement`, type strings `dict`/`DICTIONARY`).
fn bad_dict(interp: &mut Interp, e: crate::dict::DictError) -> Code {
    interp.error_with_code(&e.message_bytes(), e.error_code())
}

/// `key "…" not known in dictionary` with `TCL LOOKUP DICT <key>`.
fn key_not_known(interp: &mut Interp, key: &[u8]) -> Code {
    let mut m = b"key \"".to_vec();
    m.extend_from_slice(key);
    m.extend_from_slice(b"\" not known in dictionary");
    let code = crate::interp::error_code_list(&[b"TCL", b"LOOKUP", b"DICT", key]);
    interp.error_with_code(&m, &code)
}

fn cant_set(interp: &mut Interp, name: &[u8]) -> Code {
    let mut m = b"can't set \"".to_vec();
    m.extend_from_slice(name);
    m.extend_from_slice(b"\": variable is array");
    interp.set_error(&m)
}
fn no_such_var(interp: &mut Interp, name: &[u8]) -> Code {
    let mut m = b"can't read \"".to_vec();
    m.extend_from_slice(name);
    m.extend_from_slice(b"\": no such variable");
    interp.set_error(&m)
}

/// Free a freshly created (`rc 0`) object not stored anywhere.
fn drop_fresh(obj: *mut TclObj) {
    // SAFETY: `obj` is a live rc-0 object; retain-then-release frees it cleanly.
    unsafe {
        obj::incr_ref_count(obj);
        obj::decr_ref_count(obj);
    }
}

#[cfg(test)]
mod tests {
    use crate::counters;
    use crate::interp::{Code, Interp};

    fn run(src: &[u8]) -> (Code, Vec<u8>) {
        counters::reset();
        let (code, bytes);
        {
            let mut i = Interp::new();
            code = i.eval_str(src);
            bytes = i.result_bytes();
        }
        assert_eq!(
            counters::finalize(),
            0,
            "leak: {} objs {} bufs",
            counters::live_objs(),
            counters::live_bufs()
        );
        assert_eq!(counters::double_free_count(), 0);
        (code, bytes)
    }
    fn ok(src: &[u8]) -> Vec<u8> {
        let (c, b) = run(src);
        assert_eq!(c, Code::Ok, "result={:?}", String::from_utf8_lossy(&b));
        b
    }

    #[test]
    fn dict_size_leaves_the_cached_dictionary_unstringified() {
        let mut interp = Interp::new();
        assert_eq!(
            interp.eval_str(
                b"oo::object create ::reader; oo::objdefine ::reader forward size ::tcl::dict::size"
            ),
            Code::Ok
        );
        for command in [b"dict size $d".as_slice(), b"::reader size $d".as_slice()] {
            assert_eq!(interp.eval_str(b"set d [dict create key value]"), Code::Ok);
            let dictionary = interp.var_get(b"d").unwrap();
            assert!(!crate::obj::has_string_rep(dictionary));

            assert_eq!(interp.eval_str(command), Code::Ok);
            assert_eq!(interp.result_bytes(), b"1");
            assert!(!crate::obj::has_string_rep(dictionary));
        }
    }

    #[test]
    fn dict_set_in_a_proc_keeps_the_value_unstringified() {
        let mut interp = Interp::new();
        interp.set_runtime_version(tcl_dialect::TclVersion::V8_6);
        assert_eq!(
            interp.eval_str(b"proc store {} {global d; dict set target key $d}"),
            Code::Ok
        );
        assert_eq!(
            interp.eval_str(b"set d [dict create nested value]"),
            Code::Ok
        );
        let dictionary = interp.var_get(b"d").unwrap();
        assert!(!crate::obj::has_string_rep(dictionary));

        assert_eq!(interp.eval_str(b"store"), Code::Ok);
        assert!(!crate::obj::has_string_rep(dictionary));
        interp.var_set(b"stored", interp.get_obj_result()).unwrap();
        assert_eq!(interp.eval_str(b"dict get $stored key nested"), Code::Ok);
        assert_eq!(interp.result_bytes(), b"value");
    }

    /// `dict` is a `TclMakeEnsemble` command, so its exact-then-unique-prefix
    /// scan and its whole miss sentence belong to `tcl_cmd_core::ensemble`
    /// rather than a hand-rolled 22-entry literal. `dict filter`'s type word
    /// is a `Tcl_GetIndexFromObj(…, "filterType", 0)` table in the shared
    /// core.
    ///
    /// tclsh 9.0.4:
    ///   dict k {a 1}          -> a       ;  dict si {a 1} -> 1
    ///   dict g {a 1} a        -> unknown or ambiguous subcommand "g": must be
    ///                            append, create, exists, filter, for, get,
    ///                            getdef, getwithdefault, incr, info, keys,
    ///                            lappend, map, merge, remove, replace, set,
    ///                            size, unset, update, values, or with
    ///   dict {} {a 1}         -> unknown or ambiguous subcommand "": must be <same>
    ///   dict filter {a 1} k * -> a 1
    ///   dict filter {a 1} {} *-> ambiguous filterType "": must be key, script, or value
    #[test]
    fn dict_ensemble_and_filter_type_resolve_like_tclsh() {
        const MUST: &str = "must be append, create, exists, filter, for, get, getdef, \
                            getwithdefault, incr, info, keys, lappend, map, merge, remove, \
                            replace, set, size, unset, update, values, or with";
        let err_of = |src: &[u8]| {
            let (c, b) = run(src);
            assert_eq!(c, Code::Error, "expected an error");
            String::from_utf8_lossy(&b).into_owned()
        };
        assert_eq!(ok(b"dict k {a 1}"), b"a");
        assert_eq!(ok(b"dict si {a 1}"), b"1");
        assert_eq!(
            err_of(b"dict g {a 1} a"),
            format!("unknown or ambiguous subcommand \"g\": {MUST}")
        );
        assert_eq!(
            err_of(b"dict {} {a 1}"),
            format!("unknown or ambiguous subcommand \"\": {MUST}")
        );
        assert_eq!(ok(b"dict filter {a 1} k *"), b"a 1");
        assert_eq!(
            err_of(b"dict filter {a 1} {} *"),
            "ambiguous filterType \"\": must be key, script, or value"
        );
    }

    #[test]
    fn create_get_size() {
        assert_eq!(ok(b"dict create a 1 b 2"), b"a 1 b 2");
        assert_eq!(ok(b"dict get {a 1 b 2} b"), b"2");
        assert_eq!(ok(b"dict size {a 1 b 2 c 3}"), b"3");
        assert_eq!(ok(b"dict exists {a 1 b 2} b"), b"1");
        assert_eq!(ok(b"dict exists {a 1 b 2} z"), b"0");
    }

    /// The runtime adapter uses the same Tcl-hash layout and formatter as the
    /// native VM. Exact Tcl 9.0.4 result for this freshly parsed dictionary.
    #[test]
    fn info_uses_the_shared_hash_statistics_owner() {
        assert_eq!(
            ok(b"dict info {a 1 b 2}"),
            b"2 entries in table, 4 buckets\n\
              number of buckets with 0 entries: 2\n\
              number of buckets with 1 entries: 2\n\
              number of buckets with 2 entries: 0\n\
              number of buckets with 3 entries: 0\n\
              number of buckets with 4 entries: 0\n\
              number of buckets with 5 entries: 0\n\
              number of buckets with 6 entries: 0\n\
              number of buckets with 7 entries: 0\n\
              number of buckets with 8 entries: 0\n\
              number of buckets with 9 entries: 0\n\
              number of buckets with 10 or more entries: 0\n\
              average search distance for entry: 1.0"
        );

        let (code, message) = run(b"rename dict d; d info");
        assert_eq!(code, Code::Error);
        assert_eq!(message, b"wrong # args: should be \"d info dictionary\"");

        use std::fmt::Write as _;

        let mut retained_script = "set d {};".to_owned();
        for index in 0..13 {
            write!(retained_script, "dict set d k{index} {index};")
                .expect("writing to a String cannot fail");
        }
        for index in 0..12 {
            write!(retained_script, "dict unset d k{index};")
                .expect("writing to a String cannot fail");
        }
        retained_script.push_str("dict info $d");
        assert_eq!(
            ok(retained_script.as_bytes()),
            b"1 entries in table, 16 buckets\n\
              number of buckets with 0 entries: 15\n\
              number of buckets with 1 entries: 1\n\
              number of buckets with 2 entries: 0\n\
              number of buckets with 3 entries: 0\n\
              number of buckets with 4 entries: 0\n\
              number of buckets with 5 entries: 0\n\
              number of buckets with 6 entries: 0\n\
              number of buckets with 7 entries: 0\n\
              number of buckets with 8 entries: 0\n\
              number of buckets with 9 entries: 0\n\
              number of buckets with 10 or more entries: 0\n\
              average search distance for entry: 1.0"
        );

        let mut cow_script = "set d {};".to_owned();
        for index in 0..13 {
            write!(cow_script, "dict set d k{index} {index};")
                .expect("writing to a String cannot fail");
        }
        for index in 0..12 {
            write!(cow_script, "dict unset d k{index};").expect("writing to a String cannot fail");
        }
        cow_script.push_str(
            "set e $d;dict set d x 1;set f $e;dict unset e k12;\
             list \
                 [lindex [split [dict info $d] \\n] 0] \
                 [lindex [split [dict info $e] \\n] 0] \
                 [lindex [split [dict info $f] \\n] 0]",
        );
        assert_eq!(
            ok(cow_script.as_bytes()),
            b"{2 entries in table, 4 buckets} \
              {0 entries in table, 4 buckets} \
              {1 entries in table, 16 buckets}"
        );
    }

    #[test]
    fn keys_values_insertion_order() {
        assert_eq!(ok(b"dict keys {z 1 a 2 m 3}"), b"z a m"); // not sorted
        assert_eq!(ok(b"dict values {z 1 a 2 m 3}"), b"1 2 3");
    }

    #[test]
    fn set_and_unset_variable_cow() {
        assert_eq!(ok(b"dict set d a 1; dict set d b 2"), b"a 1 b 2");
        assert_eq!(ok(b"set d {a 1 b 2}; dict unset d a"), b"b 2");
        // overwrite keeps key position
        assert_eq!(
            ok(b"dict set d x 1; dict set d y 2; dict set d x 9"),
            b"x 9 y 2"
        );
    }

    /// A moderately nested `dict set`/`dict unset` key path (well under any
    /// depth that would have stressed the original recursion) still produces
    /// exactly the nested structure the recursive version did — the
    /// iterative rewrite must not change ordinary behaviour.
    #[test]
    fn moderately_nested_dict_path_set_unset_unaffected() {
        assert_eq!(ok(b"dict set d a b c 1"), b"a {b {c 1}}");
        assert_eq!(
            ok(b"set d {a {b {c 1 d 2}}}; dict unset d a b c; set d"),
            b"a {b {d 2}}"
        );
        // A missing intermediate segment still errors the same way.
        let (c, b) = run(b"set d {a {}}; dict unset d a b c");
        assert_eq!(c, Code::Error);
        assert_eq!(b, b"key \"b\" not known in dictionary");
    }

    /// Regression coverage for the native-stack recursion hazard
    /// `dict_path_set`/`dict_path_unset` avoid by being iterative: `dict set
    /// d {*}[lrepeat N k] v` makes the path length (and so the native
    /// recursion depth a recursive implementation would cost) trivially
    /// attacker-controlled via `{*}` argument expansion. The
    /// descend-then-rebind shape here (see `dict_path_set`'s doc comment) is
    /// an explicit loop + stack, which removes the recursion — and so the
    /// whole crash class — entirely, rather than merely bounding it.
    ///
    /// Empirically (a throwaway probe temporarily reproducing the exact
    /// pre-fix recursive shape in-place, run then reverted per this sweep's
    /// calibration process — see `docs/design/compiler/
    /// recursive-descent-depth-limits.md`): via this exact
    /// `dict set d {*}[lrepeat N k] v` pipeline, unguarded `dict_path_set`
    /// overflowed the native stack (SIGABRT) between depth 3000-3600 on
    /// `cargo test`'s per-test default stack. 3800 is past that crash range.
    ///
    /// Reading the result also forces the whole nest's string rep, which was
    /// a second, independent recursion of the same shape: a dict value that
    /// is itself a dict reached `dict_update_string` again through
    /// `bytes_of`, one native frame per level. That overflowed between depth
    /// 3400-3600 on macOS/aarch64 — inside this test's range, so the test
    /// caught it there while passing on the wider Linux frames.
    /// `dict::generate_nested_string_reps` now writes the nest deepest-first
    /// on an explicit stack, so this test covers both.
    ///
    /// The depth is deliberately not much larger: constructing this deep a
    /// dict also builds a linked chain of that many nested `TclObj` dicts,
    /// and freeing that chain recursively (this runtime's refcounted
    /// `TclObj` drop, entirely unrelated to `dict_path_set`/`dict_path_unset`
    /// and to the string rep, and out of scope here) is itself unguarded and
    /// was independently observed to overflow the same stack between depth
    /// 4200-4300 — noted here for whoever triages that separately, matching
    /// this sweep's note about `self_reachable`'s distinct
    /// algorithmic-complexity issue in `cmd_oo.rs`. The assertion is that a
    /// deep `dict set`/`dict unset` completes (`Code::Ok`) at all, not what
    /// the resulting (huge) dict string is.
    #[test]
    fn deeply_nested_dict_path_set_and_unset_survive() {
        const DEPTH: usize = 3800;
        let set_src = format!("dict set d {{*}}[lrepeat {DEPTH} k] v");
        ok(set_src.as_bytes());
        let unset_src =
            format!("dict set d {{*}}[lrepeat {DEPTH} k] v; dict unset d {{*}}[lrepeat {DEPTH} k]");
        ok(unset_src.as_bytes());
    }

    #[test]
    fn merge_later_wins_first_position_kept() {
        assert_eq!(ok(b"dict merge {a 1 b 2} {b 9 c 3}"), b"a 1 b 9 c 3");
    }

    #[test]
    fn replace_and_remove() {
        // `replace` upserts (existing key keeps position; new key appends).
        assert_eq!(ok(b"dict replace {a 1 b 2} b 3 c 4"), b"a 1 b 3 c 4");
        assert_eq!(ok(b"dict replace {a 1 b 2}"), b"a 1 b 2");
        // `remove` drops the named keys; a missing key is not an error.
        assert_eq!(ok(b"dict remove {a 1 b 2 c 3} b d"), b"a 1 c 3");
        assert_eq!(ok(b"dict remove {a 1 b 2}"), b"a 1 b 2");
        // An odd key/value count to `replace` is a wrong-# args error.
        let (c, _) = run(b"dict replace {a 1} b");
        assert_eq!(c, Code::Error);
    }

    #[test]
    fn getdef_returns_default_on_miss() {
        assert_eq!(ok(b"dict getdef {a 1 b 2} a X"), b"1");
        assert_eq!(ok(b"dict getdef {a 1 b 2} z X"), b"X");
        // Nested key path.
        assert_eq!(ok(b"dict getdef {a {b 1}} a b X"), b"1");
        assert_eq!(ok(b"dict getdef {a {b 1}} a z X"), b"X");
        // The alias behaves identically and echoes its own name on misuse.
        assert_eq!(ok(b"dict getwithdefault {a 1} z D"), b"D");
        let (c, b) = run(b"dict getwithdefault {a 1} z");
        assert_eq!(c, Code::Error);
        assert!(b.starts_with(b"wrong # args"));
        assert!(b.windows(14).any(|w| w == b"getwithdefault"));
    }

    #[test]
    fn dict_for_iterates_in_order() {
        assert_eq!(
            ok(b"set out {}; dict for {k v} {a 1 b 2 c 3} { lappend out $k=$v }; set out"),
            b"a=1 b=2 c=3"
        );
    }

    #[test]
    fn get_missing_key_errors() {
        let (c, b) = run(b"dict get {a 1} z");
        assert_eq!(c, Code::Error);
        assert_eq!(b, b"key \"z\" not known in dictionary");
    }

    // Needs the numeric tower: the filter scripts test via `expr`.
    #[cfg(have_tommath)]
    #[test]
    fn filter_key_value_via_shared_core() {
        // `key`/`value` globs now come from `tcl_cmd_core::dict`.
        assert_eq!(ok(b"dict filter {a 1 b 2 aa 3} key a*"), b"a 1 aa 3");
        assert_eq!(ok(b"dict filter {a 1 b 2 aa 3} value 2"), b"b 2");
        assert_eq!(ok(b"dict filter {a 1 b 2} key"), b""); // no patterns → empty
                                                           // The filterType is validated *before* the dict is parsed (was a bug:
                                                           // a bad dict + bogus type reported the dict error first).
        let (c, b) = run(b"dict filter {a b c} bogus");
        assert_eq!(c, Code::Error);
        assert_eq!(
            b,
            b"bad filterType \"bogus\": must be key, script, or value"
        );
        // `script` stays in the runtime adapter (Family-B).
        assert_eq!(
            ok(b"dict filter {a 1 b 2 c 3} script {k v} {expr {$v > 1}}"),
            b"b 2 c 3"
        );
    }
    /// The **read-only** dict path reports value-parse failures
    /// with the dict noun, the junk fragment, and the dict `errorCode`.
    ///
    /// `size`/`info`/`get`/`keys`/`values`/`merge`/`filter`/`replace`/`remove`/
    /// `getdef` reach C's parser only through `dispatch_canon`, which decodes
    /// with the shared **list** codec. Two things have to be corrected on the
    /// way out: the shared core's message arrives list-worded and needs
    /// translating (otherwise `dict size` would say `list element in braces
    /// …` with `errorCode` `NONE`), and `ValueOps::list_elements` must report
    /// the full `TclFindElement` sentence rather than `ListError::message`'s
    /// fragment-less prefix.
    ///
    /// The mutating path was already correct via `bad_dict`; it is included
    /// here as a regression net. Byte-checked against `tclsh9.0.4`.
    #[test]
    fn read_only_dict_path_uses_the_dict_noun_fragment_and_error_code() {
        // `{b}c` — a brace-delimited element followed by junk.
        const BAD: &[u8] = b"set d [binary format H* 612031207b627d632064]; ";
        const JUNK: &[u8] = b"dict element in braces followed by \"c\" instead of space";
        for sub in [
            &b"dict size $d"[..],
            &b"dict info $d"[..],
            &b"dict get $d a"[..],
            &b"dict keys $d"[..],
            &b"dict values $d"[..],
            &b"dict merge $d"[..],
            &b"dict filter $d key *"[..],
            &b"dict replace $d q 1"[..],
            &b"dict remove $d q"[..],
            &b"dict getdef $d q Z"[..],
        ] {
            let (c, b) = run(&[BAD, sub].concat());
            assert_eq!(c, Code::Error, "{}", String::from_utf8_lossy(sub));
            assert_eq!(b, JUNK, "{}", String::from_utf8_lossy(sub));
            let (_, ec) = run(&[BAD, b"catch {", sub, b"}; set ::errorCode"].concat());
            assert_eq!(
                ec,
                b"TCL VALUE DICTIONARY JUNK",
                "{} errorCode",
                String::from_utf8_lossy(sub)
            );
        }
        // The other three parse failures, on the read path.
        for (hexset, msg, code) in [
            (
                &b"set d [binary format H* 61203120226222632064]; "[..],
                &b"dict element in quotes followed by \"c\" instead of space"[..],
                &b"TCL VALUE DICTIONARY JUNK"[..],
            ),
            (
                &b"set d [binary format H* 612031207b62]; "[..],
                &b"unmatched open brace in dict"[..],
                &b"TCL VALUE DICTIONARY BRACE"[..],
            ),
            (
                &b"set d [binary format H* 6120312062]; "[..],
                &b"missing value to go with key"[..],
                &b"TCL VALUE DICTIONARY"[..],
            ),
        ] {
            let (c, b) = run(&[hexset, b"dict size $d"].concat());
            assert_eq!(c, Code::Error);
            assert_eq!(b, msg);
            let (_, ec) = run(&[hexset, b"catch {dict size $d}; set ::errorCode"].concat());
            assert_eq!(ec, code);
        }
        // The *list* noun is untouched — the two must stay distinguishable.
        let (c, b) = run(&[BAD, b"llength $d"].concat());
        assert_eq!(c, Code::Error);
        assert_eq!(
            b,
            b"list element in braces followed by \"c\" instead of space"
        );
    }

    /// `dict lappend` onto a non-dict does not silently succeed, and this
    /// pins why.
    ///
    /// The three shapes a value can relate to `dict`, each matching C Tcl
    /// 9.0.4 *and* 8.6.16 byte-for-byte in message text and `errorCode`:
    ///
    /// | value     | outcome |
    /// |-----------|---------|
    /// | `"a b"`   | accepted — it *is* a valid one-entry dict |
    /// | `"a b c"` | `missing value to go with key` / `TCL VALUE DICTIONARY` |
    /// | `"{"`     | `unmatched open brace in dict` / `TCL VALUE DICTIONARY BRACE` |
    ///
    /// The even-length accept is correct and is the shape most easily
    /// mistaken for the reported bug.  What the fuzzer actually found (seed
    /// 90022) was `set b 5; namespace eval n2 { dict incr b qux 1 }`: under
    /// the 8.6 oracle the relative `b` fell back to the global `5`, which is
    /// not a dict, so C raised — under 9.0 it binds a fresh `::n2::b` and
    /// succeeds.  That is finding (1)'s resolution rule seen through a `dict`
    /// command, not a dict-validation defect.
    #[test]
    fn dict_lappend_validation_matches_c_tcl_for_every_non_dict_shape() {
        // A valid (even-length) dict is accepted — not a bug.
        assert_eq!(ok(b"set d {a b}; dict lappend d k v"), b"a b k v");
        // Odd length and unbalanced braces both raise, with C's exact text.
        for (script, msg, code) in [
            (
                &b"set d {a b c}; dict lappend d k v"[..],
                &b"missing value to go with key"[..],
                &b"TCL VALUE DICTIONARY"[..],
            ),
            (
                b"set d \\{; dict lappend d k v",
                b"unmatched open brace in dict",
                b"TCL VALUE DICTIONARY BRACE",
            ),
            (
                b"set d {{a}x b}; dict lappend d k v",
                b"dict element in braces followed by \"x\" instead of space",
                b"TCL VALUE DICTIONARY JUNK",
            ),
        ] {
            let (c, b) = run(script);
            assert_eq!(c, Code::Error, "{}", String::from_utf8_lossy(script));
            assert_eq!(b, msg, "message text");
            // `errorCode` is part of the contract, not just the raise bit.
            // Wrapped in `catch` so evaluation reaches the read.
            let (_, ec) = run(&[b"catch {", script, b"}; set ::errorCode"].concat());
            assert_eq!(ec, code, "errorCode");
        }
    }

    /// The dict-validation answer must come from the *value*, never from
    /// whichever internal representation it happens to be carrying — a
    /// shimmered list and an identical pure string must agree.  All six
    /// pinned against C Tcl 9.0.4 and 8.6.16.
    #[test]
    fn dict_lappend_validation_is_unaffected_by_shimmering() {
        // Built as a 3-element list, so it arrives with a list intrep.
        let (c, b) = run(b"set v {}; lappend v a; lappend v b; lappend v c; dict lappend v k x");
        assert_eq!(c, Code::Error, "a shimmered odd-length list still raises");
        assert_eq!(b, b"missing value to go with key");
        // The same odd-length value as a pure string agrees.
        let (c2, b2) = run(b"set v {a b c}; string length $v; dict lappend v k x");
        assert_eq!(c2, Code::Error);
        assert_eq!(b2, b, "string rep and list rep must give the same answer");
        // An even-length shimmered list is accepted, as it is a valid dict.
        assert_eq!(
            ok(b"set v {}; lappend v a; lappend v b; dict lappend v k x"),
            b"a b k x"
        );
        // dict -> string -> list -> dict round trip: appending " c" makes it
        // odd, and `llength` forces a list intrep before `dict lappend` sees it.
        let (c3, b3) =
            run(b"set v [dict create a 1 b 2]; append v { c}; llength $v; dict lappend v k x");
        assert_eq!(c3, Code::Error);
        assert_eq!(b3, b"missing value to go with key");
        // A value that already has a dict intrep stays valid after `llength`
        // forces a list rep over it.
        assert_eq!(
            ok(b"set v [dict create a 1]; llength $v; dict lappend v k x"),
            b"a 1 k x"
        );
    }
}
