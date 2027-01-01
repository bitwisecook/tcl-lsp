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

//! Built-in commands.
//!
//! A minimal set — `set`, `incr`, `return`, `unset` — sufficient to drive the
//! eval loop end to end and prove command substitution + variable integration.
//! The full builtin surface (string/list/dict/expr/control-flow/proc/…) lives
//! in the sibling `cmd_*` modules, each with its own tcltest coverage.
//!
//! Each handler matches the [`BuiltinFn`](crate::interp::BuiltinFn) shape:
//! `argv[0]` is the command name (Tcl's `objv` convention).

use tcl_syntax::expr::operators::{ALL_BIN_OPS, ALL_UNARY_OPS};

use crate::frame::{split_array_ref, VarError};
use crate::interp::drop_fresh;
#[cfg(have_tommath)]
use crate::interp::ExpressionPlace;
use crate::interp::{obj_bytes, Code, Interp, SubstPlace};
use crate::obj::{self, TclObj};
use tcl_cmd_core::{error::VarLookup, VarMiss, VarOp};
use tcl_runtime_api::error_stack::{validate_error_stack, ErrorStackValueError};

/// Register the starter builtins on a fresh interp.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"set", set);
    interp.register_builtin(b"incr", incr);
    interp.register_builtin(b"const", const_cmd);
    interp.register_builtin(b"return", ret);
    interp.register_builtin(b"unset", unset);
    interp.register_builtin(b"exit", exit_cmd);
    interp.register_builtin(b"subst", subst_cmd);
    crate::cmd_scan::install(interp);
    crate::cmd_format::install(interp);
    crate::cmd_binary::install(interp);
    crate::cmd_clock::install(interp);
    // `expr` needs the numeric tower (libtommath); registered only when linked.
    #[cfg(have_tommath)]
    interp.register_builtin(b"expr", expr_cmd);
    // `::tcl::mathfunc::*` are real commands `expr`'s function path resolves
    // through (overridable); they need the tower too.
    #[cfg(have_tommath)]
    crate::cmd_mathfunc::install(interp);
    // `::tcl::mathop::*` — the operators as real commands (tower-gated).
    #[cfg(have_tommath)]
    crate::cmd_mathop::install(interp);
    crate::cmd_list::install(interp);
    #[cfg(have_tommath)]
    crate::cmd_lseq::install(interp);
    #[cfg(have_tommath)]
    crate::cmd_list_math::install(interp);
    crate::cmd_dict::install(interp);
    crate::cmd_alias::install(interp);
    crate::cmd_namespace::install(interp);
    crate::cmd_var::install(interp);
    crate::cmd_control::install(interp);
    crate::cmd_proc::install(interp);
    crate::cmd_error::install(interp);
    crate::cmd_eval::install(interp);
    crate::cmd_info::install(interp);
    crate::cmd_array::install(interp);
    crate::cmd_switch::install(interp);
    crate::cmd_package::install(interp);
    crate::cmd_fs::install(interp);
    crate::cmd_misc::install(interp);
    crate::cmd_chan::install(interp);
    crate::cmd_zlib::install(interp);
    crate::cmd_trace::install(interp);
    // The event loop (`after`/`vwait`/`update`) — registers `update`, replacing
    // the bgerror-only stub in `cmd_alias`.
    crate::cmd_event::install(interp);
    crate::cmd_coro::install(interp);
    // `regexp`/`regsub`, on the pure-Rust `tcl-regex` ARE engine.
    crate::cmd_regex::install(interp);
    // TclOO last: its `variable`/`self`/`my`/`next` intentionally override the
    // base `variable` (OO-aware inside `oo::define`, forwarding otherwise).
    crate::cmd_oo::install(interp);
    crate::cmd_unicode::install(interp);
    // `string` last, as the registration order has always had it.
    crate::cmd_string::install(interp);
    crate::cmd_ensemble::install(interp);
    crate::cmd_registry::select(interp);
    // With the handler table complete, attach the registry's identities to the
    // builtins in it.
    interp.attach_identities();
}

/// Commands that only a build with the numeric tower registers: `expr`, the
/// expression-driven control commands, numeric list commands, and the
/// `::tcl::mathop::*` and `::tcl::mathfunc::*` families. A build without the
/// tower registers none of
/// them and reports them as needing it
/// ([`tcl_runtime_api::RegisteredBacking::NeedsNumericTower`]), so a consumer
/// of the backing report reads one answer for the registration surface whether
/// or not libtommath was available when the runtime was built. Names are
/// without a leading `::`.
#[cfg(any(not(have_tommath), test))]
pub(crate) fn tower_command_names() -> Vec<String> {
    let mut names: Vec<String> = [
        "expr", "if", "while", "for", "lseq", "divmod", "frexp", "modf", "remquo",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    names.extend(
        mathop_names()
            .into_iter()
            .map(|op| format!("tcl::mathop::{op}")),
    );
    names.extend(
        mathfunc_names()
            .into_iter()
            .map(|name| format!("tcl::mathfunc::{name}")),
    );
    names
}

/// Every operator spelling with a `::tcl::mathop` command form — derived from
/// `tcl_syntax::expr::operators`, the single source of truth for which
/// operators exist and whether they have a mathop command form at all,
/// rather than a hand-typed list that could silently drift from the
/// operator grammar it mirrors.
///
/// `BinOp`/`UnaryOp` share a spelling for `-`/`+` (`Sub`/`Neg`, `Add`/`Pos`) —
/// one command handles both the fold and the single-argument reading, so the
/// binary pass alone already covers them; the unary pass only contributes
/// truly unary-only spellings (`~`, `!`).
pub(crate) fn mathop_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = ALL_BIN_OPS
        .iter()
        .filter_map(|op| op.spec().mathop_shape.map(|_| op.spec().spelling))
        .collect();
    for op in ALL_UNARY_OPS {
        if op.spec().mathop_shape.is_some() {
            let spelling = op.spec().spelling;
            if !names.contains(&spelling) {
                names.push(spelling);
            }
        }
    }
    names
}

/// Every math function name — registered as `::tcl::mathfunc::<name>`. Most
/// forward to the shared [`dispatch`]; `rand`/`srand` are handled inline
/// (interp state).
///
/// Derived from `tcl_syntax::expr::mathfunc::all()` rather than a hand-typed
/// list, so this loop cannot drift out of sync with `dispatch()` (the
/// function it wires every one of these names up to): a function
/// `dispatch()` implements but a stale hand-typed list omitted would report
/// "invalid command name" instead of dispatching.
pub(crate) fn mathfunc_names() -> Vec<&'static str> {
    tcl_syntax::expr::mathfunc::all()
        .into_iter()
        .map(|spec| spec.name)
        .collect()
}

/// The error of a loop that could not store into its variable `name`, the
/// `position`th of its group.
pub(crate) fn loop_store_failed(
    interp: &mut Interp,
    (command, position, name): (&str, usize, &[u8]),
    e: VarError,
    compiled: bool,
) -> Code {
    use tcl_cmd_core::var::{loop_store_failure, LoopStoreFailure};
    let failed = var_error(interp, name, e);
    let name = String::from_utf8_lossy(name);
    let release = interp.runtime_version();
    match loop_store_failure(command, position, &name, release, compiled) {
        LoopStoreFailure::Replaced(message) => replaced_error(interp, &message),
        LoopStoreFailure::Traced(frame) => {
            interp.append_frame_noline(frame.as_bytes());
            failed
        }
        LoopStoreFailure::Plain => failed,
    }
}

/// `message` as a new error, without the trace of the one it replaces.
pub(crate) fn replaced_error(interp: &mut Interp, message: &str) -> Code {
    interp.keep_new_error_only();
    interp.set_error(message.as_bytes())
}

pub(crate) fn var_error(interp: &mut Interp, name: &[u8], e: VarError) -> Code {
    // A write-trace error: wrap the trace's own message (stashed in pending_err)
    // as `can't set "name": <msg>` (C's TclObjVarErrMsg), *keeping* the
    // errorInfo chain the trace machinery already built.
    if e == VarError::TraceError {
        let reason = interp
            .traces
            .borrow_mut()
            .pending_err
            .take()
            .unwrap_or_default();
        return interp.var_trace_error(name, b"write", &reason);
    }
    let (base, elem) = split_array_ref(name);
    let miss = match e {
        VarError::Confined => return interp.confined_store_error(name),
        VarError::DetachedElement => {
            return interp.report_variable_miss(VarOp::Set, name, None, VarMiss::DetachedElement);
        }
        VarError::IsArray => VarMiss::IsArray,
        VarError::IsScalar => VarMiss::NotArray,
        VarError::NoSuchNamespace => VarMiss::ParentNamespace,
        VarError::IsConstant => VarMiss::Constant,
        VarError::TraceError => unreachable!("handled above"),
    };
    interp.report_variable_miss(VarOp::Set, &base, elem.as_deref(), miss)
}

/// Publish a failed `set`/`incr` store from the split spelling already used by
/// the lookup. Trace and confinement errors retain their existing metadata.
pub(crate) fn split_store_error(
    interp: &mut Interp,
    lookup: VarLookup,
    name: &[u8],
    base: &[u8],
    index: Option<&[u8]>,
    error: VarError,
) -> Code {
    let miss = match error {
        VarError::IsArray => VarMiss::IsArray,
        VarError::IsScalar => VarMiss::NotArray,
        VarError::NoSuchNamespace => VarMiss::ParentNamespace,
        VarError::IsConstant => VarMiss::Constant,
        VarError::DetachedElement => VarMiss::DetachedElement,
        VarError::TraceError | VarError::Confined => return var_error(interp, name, error),
    };
    interp.report_variable_miss_as(VarOp::Set, base, index, miss, lookup)
}

/// `can't incr "name": variable is a constant` when `incr` targets a `const`
/// scalar (C checks this before the read-modify-write, so no read trace fires).
fn incr_constant_error(
    interp: &mut Interp,
    base: &[u8],
    elem: &Option<Vec<u8>>,
    name: &[u8],
) -> Option<Code> {
    if elem.is_none() && interp.is_constant(base) {
        return Some(interp.report_variable_miss(VarOp::Incr, name, None, VarMiss::Constant));
    }
    None
}

/// `const varName value` (TIP 677) — set `varName` and flag it unmodifiable.
/// Re-`const`'ing an existing constant is a silent no-op; any other existing
/// variable, an array, or an array element is an error.
fn const_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 3 {
        return interp.wrong_args(b"const varName value");
    }
    let name = obj_bytes(argv[1]);
    let (base, elem) = split_array_ref(&name);
    if !interp.parent_namespace_exists(&base) {
        return crate::cmd_var::no_namespace(interp, b"const", &name);
    }
    // `const X(a)` — a constant may not be an array element.
    if elem.is_some() {
        return make_constant_error(interp, &name, b"name refers to an element in an array");
    }
    // `const X` where X is already an array.
    if interp.var_is_array(&base) {
        return make_constant_error(interp, &name, b"variable is array");
    }
    // Already defined: a constant is a no-op; anything else already exists.
    if interp.var_exists(&base) {
        if interp.is_constant(&base) {
            interp.set_result_bytes(b""); // C's `const` yields an empty result
            return Code::Ok;
        }
        return make_constant_error(interp, &name, b"variable already exists");
    }
    // Set the value (firing write traces; a trace error aborts the const), then
    // flag the cell constant.
    match interp.var_set(&base, argv[2]) {
        Ok(()) => {
            interp.mark_constant(&base);
            interp.set_result_bytes(b""); // C's `const` yields an empty result
            Code::Ok
        }
        Err(e) => var_error(interp, &name, e),
    }
}

/// `can't make constant "name": <reason>` (the `const` command's lookup errors).
fn make_constant_error(interp: &mut Interp, name: &[u8], reason: &[u8]) -> Code {
    let mut msg = b"can't make constant \"".to_vec();
    msg.extend_from_slice(name);
    msg.extend_from_slice(b"\": ");
    msg.extend_from_slice(reason);
    interp.error_with_code(&msg, b"TCL LOOKUP CONST")
}

// set

/// `set varName ?value?` — write (returns the value) or read (returns it).
pub(crate) fn set(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    match argv.len() {
        2 => {
            let name = obj_bytes(argv[1]);
            let (base, elem) = split_array_ref(&name);
            interp.read_variable_result(argv, &base, elem.as_deref())
        }
        3 => {
            let name = obj_bytes(argv[1]);
            let (base, elem) = split_array_ref(&name);
            let value = argv[2];
            let stored = match &elem {
                Some(k) => interp.var_set_elem(&base, k, value),
                None => interp.var_set(&base, value),
            };
            match stored {
                Ok(()) => {
                    interp.set_result(value);
                    Code::Ok
                }
                Err(e) => {
                    let lookup = interp.variable_lookup(argv, 1, &base);
                    split_store_error(interp, lookup, &name, &base, elem.as_deref(), e)
                }
            }
        }
        _ => interp.wrong_args(b"set varName ?newValue?"),
    }
}

// incr

/// `incr varName ?increment?` — add (default 1) over the **numeric tower**,
/// storing and returning the sum. Both operands must be integers; the sum
/// promotes to a bignum on overflow (Tcl integers never wrap) and an existing
/// bignum cell increments correctly. Object-preserving (reads the cell's value
/// object, not its string).
#[cfg(have_tommath)]
pub(crate) fn incr(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 || argv.len() > 3 {
        return interp.wrong_args(b"incr varName ?increment?");
    }
    let name = obj_bytes(argv[1]);
    let (base, elem) = split_array_ref(&name);
    if let Some(c) = incr_constant_error(interp, &base, &elem, &name) {
        return c;
    }

    // Current cell value (borrowed; `None` for an unset variable → the shared
    // seam treats it as 0). The increment is `argv[2]` (borrowed) or a fresh 1.
    //
    // The read goes through the read-trace chokepoint: C's `TclPtrIncrObjVar`
    // fetches with `TclPtrGetVarIdx`, so `incr x` on a read-traced `x` fires
    // `read` and then `write`. A read trace that *errors* leaves
    // the fetch NULL, which C counts as 0 — so the error is swallowed here too,
    // exactly as `lappend` does.
    let cur = match interp.read_for_incr(argv, &base, elem.as_deref()) {
        Ok(cur) => cur,
        Err(code) => return code,
    };
    let one = obj::new_wide_int_obj(1);
    let amount = if argv.len() == 3 { argv[2] } else { one };

    // The numeric-tower addition is the shared `ValueOps::int_add` seam, run over
    // this runtime's bignum (overflow widens; a non-integer operand is the
    // canonical `expected integer but got "…"`). The store below — with its write
    // traces and the per-runtime result protocol — stays here, since a write
    // trace that errors must still store yet fail the command.
    let sum = tcl_syntax::value::ValueOps::int_add(interp, cur.as_ref(), &amount);
    drop_fresh(one); // the transient `1` (used or not) is no longer needed
    let sum = match sum {
        Ok(s) => s, // rc 0
        Err(e) => return interp.report_cmd_error(e.into()),
    };

    // The protected store: a write trace that rewrites or unsets
    // the cell drops the store's reference to this fresh sum, so a bare
    // `set_result` would read freed memory. `cmd_var::incr_cmd` overrides this
    // command in the table, but the body must be safe on its own — a direct
    // caller (the codegen ABI was one) must not be able to reach a use-after-free.
    match interp.store_var_result(&base, elem.as_deref(), sum) {
        Ok(()) => Code::Ok,
        Err(e) => {
            let lookup = interp.variable_lookup(argv, 1, &base);
            split_store_error(interp, lookup, &name, &base, elem.as_deref(), e)
        }
    }
}

/// `incr` fallback for a build without the bignum tower (`have_tommath` off):
/// `i64` only, failing loudly on overflow rather than wrapping.
#[cfg(not(have_tommath))]
pub(crate) fn incr(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 || argv.len() > 3 {
        return interp.wrong_args(b"incr varName ?increment?");
    }
    let name = obj_bytes(argv[1]);
    let (base, elem) = split_array_ref(&name);
    if let Some(c) = incr_constant_error(interp, &base, &elem, &name) {
        return c;
    }

    let cur = match interp.read_for_incr(argv, &base, elem.as_deref()) {
        Ok(cur) => cur.map(obj_bytes),
        Err(code) => return code,
    };
    let cur = match cur {
        Some(bytes) => match parse_i64(&bytes) {
            Some(n) => n,
            None => return not_integer(interp, &bytes),
        },
        None => 0, // incr of an unset variable starts at 0 (Tcl)
    };
    let amount = if argv.len() == 3 {
        let b = obj_bytes(argv[2]);
        match parse_i64(&b) {
            Some(n) => n,
            None => return not_integer(interp, &b),
        }
    } else {
        1
    };
    let sum = match cur.checked_add(amount) {
        Some(s) => s,
        None => return interp.set_error(b"integer overflow (bignum promotion needs the tower)"),
    };
    let obj = obj::new_wide_int_obj(sum); // rc 0
                                          // The protected store, as the tower build's `cmd_var::incr_cmd` uses: a
                                          // write trace that rewrites or unsets the cell drops the store's reference
                                          // to this fresh sum, and a bare `set_result` would then read freed memory.
                                          // It also publishes the cell's post-trace value, which is
                                          // what C returns.
    match interp.store_var_result(&base, elem.as_deref(), obj) {
        Ok(()) => Code::Ok,
        Err(e) => {
            let lookup = interp.variable_lookup(argv, 1, &base);
            split_store_error(interp, lookup, &name, &base, elem.as_deref(), e)
        }
    }
}

/// The canonical `expected integer but got "…"` for the no-tower `incr`
/// fallback. The tower build reports this through the shared `ValueOps::int_add`
/// seam instead, so this is only needed when `have_tommath` is off.
#[cfg(not(have_tommath))]
fn not_integer(interp: &mut Interp, bytes: &[u8]) -> Code {
    let mut msg = b"expected integer but got \"".to_vec();
    msg.extend_from_slice(bytes);
    msg.push(b'"');
    interp.set_error(&msg)
}

// return

/// Map a `-code` word (`ok`/`error`/`return`/`break`/`continue` or any integer)
/// to a [`Code`]; `None` for an unrecognised spelling. A non-0..4 integer maps to
/// [`Code::Other`] (`TclGetCompletionCodeFromObj`). `held` is the wide integer
/// the word's object already holds, which C reads before its spelling.
fn parse_code(b: &[u8], held: Option<i64>) -> Option<Code> {
    match b {
        b"ok" => Some(Code::Ok),
        b"error" => Some(Code::Error),
        b"return" => Some(Code::Return),
        b"break" => Some(Code::Break),
        b"continue" => Some(Code::Continue),
        _ => match held {
            Some(wide) => tcl_syntax::value::narrow_to_c_int(wide).ok(),
            None => crate::interp::parse_completion_int(b),
        }
        .map(Code::from_int),
    }
}

/// A `return -level` word as C reads it: a C `int` that is not negative.
fn return_level(word: &[u8]) -> Option<usize> {
    let obj = obj::new_string_bytes(word);
    let level = crate::typed_value::int(obj).ok();
    drop_fresh(obj);
    level.and_then(|level| usize::try_from(level).ok())
}

/// `exit ?returnCode?` — record the requested exit code and unwind uncatchably.
///
/// The embedded runtime never terminates the host process (that would kill the
/// LSP / analysis server it is embedded in). Instead it records the code (so
/// `catch` re-propagates while it is pending and the embedder can read it via
/// [`Interp::take_exit`]) and returns `Error` to unwind out of the script.
fn exit_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let code: i32 = match argv.len() {
        1 => 0,
        2 => {
            let release = interp.runtime_version();
            match tcl_cmd_core::index::read_c_int(interp, &argv[1], release) {
                Ok(status) => status,
                Err(error) => return interp.report_cmd_error(error),
            }
        }
        _ => return interp.set_error(b"wrong # args: should be \"exit ?returnCode?\""),
    };
    interp.set_exit(code);
    interp.set_result_bytes(b"");
    Code::Error
}

/// `return ?-code code? ?-level n? ?-errorcode list? ?-errorinfo info?
/// ?-options dict? ?result?` — complete with `-code` after unwinding `-level`
/// proc/source boundaries (`Tcl_ReturnObjCmd`). A `-options` dict (as produced
/// by `catch`) seeds the options; explicit flags override it.
pub(crate) fn ret(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    fn set_carried(options: &mut Vec<(Vec<u8>, Vec<u8>)>, key: &[u8], value: &[u8]) {
        if let Some((_, current)) = options.iter_mut().find(|(candidate, _)| candidate == key) {
            *current = value.to_vec();
        } else {
            options.push((key.to_vec(), value.to_vec()));
        }
    }

    // `-code` and `-level` merge last-wins across the flags and any `-options`
    // dict, and are validated once merged (`TclMergeReturnOptions`).
    let mut code_word: Option<Vec<u8>> = None;
    let mut code_held: Option<i64> = None;
    let mut level_word: Option<Vec<u8>> = None;
    let mut errorcode: Option<Vec<u8>> = None;
    let mut errorinfo: Option<Vec<u8>> = None;
    let mut errorstack: Option<Vec<u8>> = None;
    let mut carried: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();

    let release = interp.runtime_version();
    let mut i = 1;
    while i + 1 < argv.len() {
        let opt = obj_bytes(argv[i]);
        if let Some(message) = tcl_cmd_core::error::return_option_error(&opt, release) {
            return interp.set_error(message.as_bytes());
        }
        match opt.as_slice() {
            b"-code" => {
                code_word = Some(obj_bytes(argv[i + 1]));
                code_held = crate::typed_value::held_wide(argv[i + 1]);
            }
            b"-level" => level_word = Some(obj_bytes(argv[i + 1])),
            b"-errorcode" => {
                let value = obj_bytes(argv[i + 1]);
                set_carried(&mut carried, &opt, &value);
                errorcode = Some(value);
            }
            b"-errorinfo" => {
                let value = obj_bytes(argv[i + 1]);
                set_carried(&mut carried, &opt, &value);
                errorinfo = Some(value);
            }
            b"-errorstack" => {
                let value = obj_bytes(argv[i + 1]);
                set_carried(&mut carried, &opt, &value);
                errorstack = Some(value);
            }
            b"-options" => {
                // Seed control and carried pairs from the options dict.
                let opts = obj_bytes(argv[i + 1]);
                let Ok(d) = crate::parse::split_list(&opts) else {
                    return interp.set_error(b"bad -options value: expected a dictionary");
                };
                if d.len() % 2 != 0 {
                    return interp.set_error(b"bad -options value: expected a dictionary");
                }
                let mut j = 0;
                while j + 1 < d.len() {
                    match d[j].as_slice() {
                        b"-code" => {
                            code_word = Some(d[j + 1].clone());
                            code_held = None;
                        }
                        b"-level" => level_word = Some(d[j + 1].clone()),
                        b"-errorcode" => errorcode = Some(d[j + 1].clone()),
                        b"-errorinfo" => errorinfo = Some(d[j + 1].clone()),
                        b"-errorstack" => errorstack = Some(d[j + 1].clone()),
                        _ => {}
                    }
                    if !matches!(d[j].as_slice(), b"-code" | b"-level") {
                        set_carried(&mut carried, &d[j], &d[j + 1]);
                    }
                    j += 2;
                }
            }
            _ => set_carried(&mut carried, &opt, &obj_bytes(argv[i + 1])),
        }
        i += 2;
    }
    let code = match code_word {
        None => Code::Ok,
        Some(word) => match parse_code(&word, code_held) {
            Some(code) => code,
            None => {
                let mut m = b"bad completion code \"".to_vec();
                m.extend_from_slice(&word);
                m.extend_from_slice(
                    b"\": must be ok, error, return, break, continue, or an integer",
                );
                return interp.error_with_code(&m, b"TCL RESULT ILLEGAL_CODE");
            }
        },
    };
    let level = match level_word {
        None => 1,
        Some(word) => match return_level(&word) {
            Some(level) => level,
            None => {
                let mut m = b"bad -level value: expected non-negative integer but got \"".to_vec();
                m.extend_from_slice(&word);
                m.push(b'"');
                return interp.error_with_code(&m, b"TCL RESULT ILLEGAL_LEVEL");
            }
        },
    };
    // `return -code return` is a plain return from one level further out.
    let (code, level) = if code == Code::Return {
        (Code::Ok, level.saturating_add(1))
    } else {
        (code, level)
    };
    // Validate -errorcode / -errorstack (`TclMergeReturnOptions`). A malformed
    // value errors before the return takes effect, with a specific `-errorcode`.
    if let Some(ec) = &errorcode {
        if crate::parse::split_list(ec).is_err() {
            let mut m = b"bad -errorcode value: expected a list but got \"".to_vec();
            m.extend_from_slice(ec);
            m.push(b'"');
            return interp.error_with_code(&m, b"TCL RESULT ILLEGAL_ERRORCODE");
        }
    }
    if let Some(es) = errorstack
        .as_ref()
        .filter(|_| interp.runtime_version().has_error_stack())
    {
        match validate_error_stack(crate::parse::split_list(es)) {
            Err(ErrorStackValueError::NonList) => {
                let mut m = b"bad -errorstack value: expected a list but got \"".to_vec();
                m.extend_from_slice(es);
                m.push(b'"');
                return interp.error_with_code(&m, b"TCL RESULT NONLIST_ERRORSTACK");
            }
            Err(ErrorStackValueError::OddSized) => {
                let mut m = b"forbidden odd-sized list for -errorstack: \"".to_vec();
                m.extend_from_slice(es);
                m.push(b'"');
                return interp.error_with_code(&m, b"TCL RESULT ODDSIZEDLIST_ERRORSTACK");
            }
            Ok(_) => {}
        }
    }
    // The optional trailing result word.
    if i < argv.len() {
        interp.set_result(argv[i]);
    } else {
        interp.set_result_bytes(b"");
    }
    // On an error completion, populate the live exception state from the error
    // options (`TclProcessReturn`) — *not* the `::errorInfo`/`::errorCode`
    // globals, which are written only when the error is reported. This runs
    // regardless of `-level`, so a deferred (`-level > 0`) error carries its
    // info/code once the return boundary turns it into a real error.
    if code == Code::Error {
        interp.process_return_error(
            errorinfo.as_deref(),
            errorcode.as_deref(),
            errorstack.as_deref(),
        );
    }
    interp.set_return_options(carried);
    if level == 0 {
        // No unwinding: complete with `code` right here.
        code
    } else {
        interp.set_return_state(level, code);
        Code::Return
    }
}

// unset

/// `unset varName ...` — remove variables (scalars or array elements).
fn unset(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // `unset ?-nocomplain? ?--? ?name name ...?`. `-nocomplain` suppresses the
    // no-such-variable error; `--` ends option parsing (so a var literally named
    // `-nocomplain` can still be unset).
    let is = |index: usize, option: &[u8]| argv.get(index).is_some_and(|&w| obj_bytes(w) == option);
    // Each option is read once, in this order: any other word is a name.
    let nocomplain = is(1, b"-nocomplain");
    let mut i = 1 + usize::from(nocomplain);
    i += usize::from(is(i, b"--"));
    // The release's bytecode names an element's array and key apart, and a
    // procedure's compiled local by its slot (`TclCompileUnsetCmd`, which
    // before 9.0 compiles none outside a procedure body).
    let named = interp.compiled_variable_words(argv).filter(|_| {
        let release = interp.runtime_version();
        release >= tcl_dialect::TclVersion::V9_0
            || (release == tcl_dialect::TclVersion::V8_6 && interp.compiles_locals())
    });
    for (index, &a) in argv.iter().enumerate().skip(i) {
        let name = obj_bytes(a);
        let (base, elem) = split_array_ref(&name);
        let compiled = named.as_ref().is_some_and(|named| named[index]);
        let lookup = if elem.is_some() || compiled {
            interp.variable_lookup(argv, index, &base)
        } else {
            VarLookup::Name
        };
        // Confined stores refuse the removal of a variable outside the
        // activation; `-nocomplain` quiets only a missing one.
        if interp.store_escapes(&base) {
            return interp.confined_unset_error(&name);
        }
        // A constant cannot be unset (var-26.11/26.12).
        let missing = if elem.is_none() && interp.is_constant(&base) {
            Some(VarMiss::Constant)
        } else if let Some(key) = elem.as_deref() {
            let reported = compiled.then_some(base.as_slice());
            interp.var_unset_elem_result(&base, reported, key).err()
        } else {
            interp.unset_miss(&base)
        };
        if let Some(miss) = missing.filter(|_| !nocomplain) {
            return interp.report_variable_miss_as(
                VarOp::Unset,
                &base,
                elem.as_deref(),
                miss,
                lookup,
            );
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// Perform backslash, command and variable substitution on a string.
fn subst_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let version = interp.runtime_version();
    let Some((&last, [_, opts @ ..])) = argv.split_last() else {
        return interp.wrong_args(tcl_cmd_core::subst::usage(version).as_bytes());
    };
    let parsed = tcl_cmd_core::subst::options(version, opts.iter().map(|&opt| obj_bytes(opt)));
    let flags = match parsed {
        Ok(options) => crate::subst::SubstFlags {
            backslashes: options.backslashes,
            cmds: options.commands,
            vars: options.variables,
        },
        Err(message) => return interp.set_error(&message),
    };
    let src = obj_bytes(last);
    // TIP 280: a `[...]` inside the substituted string reports the line it sits
    // on, derived from the argument word's recorded source location.
    // One the release does not compile runs it as code of its own.
    let compiled = version >= tcl_dialect::TclVersion::V8_6
        && interp
            .compiled_words(argv)
            .is_some_and(|literal| literal.iter().all(|&word| word));
    let place = if compiled {
        interp
            .literal_arg_loc(last, true)
            .map_or(SubstPlace::Enclosing, |(file, line)| {
                SubstPlace::Inline(file, line)
            })
    } else {
        SubstPlace::Own
    };
    match interp.do_subst_placed(&src, flags, place) {
        Ok(bytes) => {
            interp.set_result_bytes(&bytes);
            Code::Ok
        }
        Err(code) => code, // the failing sub already set the result
    }
}

// helpers

/// Minimal Tcl integer parse for the no-tower `incr` fallback (the tower build
/// reads operands through `tcl_syntax::number` via `bignum`).
#[cfg(not(have_tommath))]
fn parse_i64(bytes: &[u8]) -> Option<i64> {
    let s = bytes;
    let mut i = 0;
    let len = s.len();
    while i < len && s[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut end = len;
    while end > i && s[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let s = &s[i..end];
    if s.is_empty() {
        return None;
    }
    let (neg, s) = match s[0] {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    if s.is_empty() {
        return None;
    }
    let (radix, digits) = if s.len() > 2 && s[0] == b'0' && (s[1] == b'x' || s[1] == b'X') {
        (16u32, &s[2..])
    } else {
        (10u32, s)
    };
    if digits.is_empty() {
        return None;
    }
    let mut acc: i64 = 0;
    for &c in digits {
        let d = (c as char).to_digit(radix)? as i64;
        acc = acc.checked_mul(radix as i64)?.checked_add(d)?;
    }
    Some(if neg { -acc } else { acc })
}

// expr

/// The interp's [`ExprCtx`](crate::expr::ExprCtx): `$var` resolves through the
/// frame store (preserving the value's object → `$bignum` stays a bignum), and
/// `[cmd]` recurses through the eval loop.
#[cfg(have_tommath)]
struct InterpExprCtx<'a> {
    interp: &'a mut Interp,
    source: &'a str,
    /// Whether the command holding the expression is compiled, the
    /// expression with it. One that is run evaluates its expression as code
    /// of its own, with its own `info frame` level.
    compiled: bool,
    place: ExpressionPlace,
    operand_start: usize,
    /// Set when a completion code propagated out of a sub-evaluation (`[cmd]`, a
    /// math function, or a `$arr(idx)` index subst) rather than originating in
    /// `expr` itself. For an *error* the inner command already built the
    /// `::errorInfo` trace, so `expr` must preserve it (and add no frame of its
    /// own) — matching C, where such an error is logged at the inner command, not
    /// at `expr`. For a non-error code (`return`/`break`/`continue` from a `[cmd]`
    /// substitution) the code propagates out of the whole `expr` (and thus out of
    /// the enclosing `if`/`while`/`for` condition).
    propagated: bool,
    /// The completion code carried by `propagated` (only meaningful when
    /// `propagated` is set). Defaults to `Error`; a `[cmd]` substitution that
    /// completes with `return`/`break`/`continue` records that code here.
    propagated_code: Code,
}

#[cfg(have_tommath)]
impl<'a> InterpExprCtx<'a> {
    fn new(interp: &'a mut Interp, source: &'a str, compiled: bool) -> Self {
        Self {
            interp,
            source,
            compiled,
            place: if compiled {
                ExpressionPlace::Inline
            } else {
                ExpressionPlace::Own
            },
            operand_start: 0,
            propagated: false,
            propagated_code: Code::Error,
        }
    }

    /// Run `evaluate` for the operand about to be evaluated, at its own line.
    fn at_operand<T>(&mut self, evaluate: impl FnOnce(&mut Interp) -> T) -> T {
        let mut before = self.source.get(..self.operand_start).unwrap_or("");
        if !self.compiled {
            // `info frame` counts the lines ahead of the first operand.
            before = &before[..before.len() - before.trim_start().len()];
        }
        let lines = before.bytes().filter(|&byte| byte == b'\n').count() as u32;
        self.interp
            .eval_expression_operand(lines, self.place, evaluate)
    }
}

#[cfg(have_tommath)]
impl crate::expr::ExprCtx for InterpExprCtx<'_> {
    fn operand_at(&mut self, start: u32) {
        self.operand_start = start as usize;
    }

    fn turns_negated_jumps(&self) -> bool {
        self.compiled && self.interp.runtime_version().optimises_bytecode()
    }

    fn read_var(&mut self, name: &str) -> Result<crate::expr::Owned, crate::expr::ExprError> {
        let (base, elem) = split_array_ref(name.as_bytes());
        // `expr {$arr($i)}`: the array index is itself substituted (Tcl parses
        // `$name(index)` with `$`/`[`/`\` substitution in the index).
        let elem = match elem {
            Some(k) if k.iter().any(|&c| matches!(c, b'$' | b'[' | b'\\')) => {
                match self
                    .interp
                    .do_subst(&k, crate::subst::SubstFlags::default())
                {
                    Ok(v) => Some(v),
                    // The index's `[cmd]` completed with a non-OK code — carry it
                    // (error, or `return`/`break`/`continue`) out of the whole
                    // expression, exactly like a `[cmd]` operand.
                    Err(code) => {
                        self.propagated = true;
                        self.propagated_code = code;
                        return Err(crate::expr::ExprError::from_bytes(obj_bytes(
                            self.interp.get_obj_result(),
                        )));
                    }
                }
            }
            other => other,
        };
        if let Some(code) = self.interp.fire_read_trace(&base, elem.as_deref()) {
            self.propagated = true;
            self.propagated_code = code;
            return Err(crate::expr::ExprError::from_bytes(obj_bytes(
                self.interp.get_obj_result(),
            )));
        }
        let obj = match &elem {
            Some(k) => self.interp.var_get_elem(&base, k),
            None => self.interp.var_get(&base),
        };
        match obj {
            Some(o) => Ok(crate::expr::Owned::retain(o)),
            None => {
                let (message, code) = self.interp.read_miss(&base, elem.as_deref());
                Err(crate::expr::ExprError::from_parts(message, code))
            }
        }
    }

    fn eval_command(&mut self, script: &str) -> Result<crate::expr::Owned, crate::expr::ExprError> {
        // A `[cmd]` operand that completes with any non-OK code (`error`, or a
        // `return`/`break`/`continue`) propagates that code out of the whole
        // expression. C does this implicitly: the bytecode for the substitution
        // returns the code, which unwinds the `expr`-bearing command. For an
        // error the interp result already holds the message + `::errorInfo`; for
        // the others it holds the substitution's result value.
        let code = self.at_operand(|interp| interp.eval_shared_script(script.as_bytes()));
        if code != Code::Ok {
            if code == Code::Error
                && !self.compiled
                && self
                    .interp
                    .runtime_version()
                    .keeps_expression_substitution_errors_logged()
            {
                self.interp.keep_error_logged();
            }
            self.propagated = true;
            self.propagated_code = code;
            return Err(crate::expr::ExprError::from_bytes(obj_bytes(
                self.interp.get_obj_result(),
            )));
        }
        Ok(crate::expr::Owned::retain(self.interp.get_obj_result()))
    }

    fn subst_string(&mut self, inner: &str) -> Result<crate::expr::Owned, crate::expr::ExprError> {
        // A `"…"` operand substitutes like a double-quoted word ($var/[cmd]/\).
        let substituted = if inner.contains('[') {
            self.at_operand(|interp| {
                interp.do_subst(inner.as_bytes(), crate::subst::SubstFlags::default())
            })
        } else {
            self.interp
                .do_subst(inner.as_bytes(), crate::subst::SubstFlags::default())
        };
        match substituted {
            Ok(v) => Ok(crate::expr::Owned::fresh(crate::obj::new_string_bytes(&v))),
            // A `"…"` operand whose `[cmd]` completed non-OK carries that code
            // (error, or `return`/`break`/`continue`) out of the expression.
            Err(code) => {
                self.propagated = true;
                self.propagated_code = code;
                Err(crate::expr::ExprError::from_bytes(obj_bytes(
                    self.interp.get_obj_result(),
                )))
            }
        }
    }

    fn call_function(
        &mut self,
        name: &str,
        args: &[crate::expr::Owned],
    ) -> Result<crate::expr::Owned, crate::expr::ExprError> {
        // Tcl 8.4 uses its closed C function table; later releases route through
        // the open command table so overridden/renamed `::tcl::mathfunc::NAME`
        // entries win. The registry owns that distinction. Args are passed as
        // live objects (object-preserving).
        let arg_ptrs: Vec<*mut TclObj> = args.iter().map(crate::expr::Owned::as_ptr).collect();
        let surface = tcl_registry::expr_surface::RuntimeExprSurface::for_tcl_version(
            self.interp.runtime_version(),
        );
        let code = match surface.math_function_call_target(name) {
            tcl_registry::expr_surface::MathFunctionCallTarget::FixedBuiltin(spec) => {
                self.interp.eval_fixed_math_call(spec, &arg_ptrs)
            }
            tcl_registry::expr_surface::MathFunctionCallTarget::CommandTable => {
                self.interp.eval_math_call(name.as_bytes(), &arg_ptrs)
            }
            tcl_registry::expr_surface::MathFunctionCallTarget::FixedTableMiss => {
                let mut message = b"unknown math function \"".to_vec();
                message.extend_from_slice(name.as_bytes());
                message.push(b'\"');
                self.interp.set_error(&message)
            }
        };
        if code == Code::Error {
            // A math-function error (e.g. `sqrt(-1)` domain error) is logged at
            // the `expr` command, not as an inner frame — so it is *not*
            // propagated; `expr` raises it as its own (`while executing`). Carry
            // the math function's `-errorcode` (TCL WRONGARGS / ARITH DOMAIN) so
            // `expr`'s re-raise preserves it.
            let msg = obj_bytes(self.interp.get_obj_result());
            let code = self.interp.error_code();
            return Err(crate::expr::ExprError::from_parts(msg, code));
        }
        Ok(crate::expr::Owned::retain(self.interp.get_obj_result()))
    }
}

/// `expr arg ?arg ...?` — concatenate the args (space-separated), parse as a Tcl
/// expression, and evaluate it over the numeric tower
/// ([shared walk](tcl_syntax::expr::eval)).
#[cfg(have_tommath)]
fn expr_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return interp.wrong_args(b"expr arg ?arg ...?");
    }
    let mut text = Vec::new();
    for (i, &a) in argv[1..].iter().enumerate() {
        if i > 0 {
            text.push(b' ');
        }
        text.extend_from_slice(&obj_bytes(a));
    }
    let Ok(src) = core::str::from_utf8(&text) else {
        return interp.set_error(b"expr operand is not valid UTF-8");
    };
    // The one-word form — `expr {$a < $b}`, the shape every compiled or hot
    // expression takes — is exactly the text of `argv[1]`, so its parse caches
    // on that object. A multi-word `expr` concatenates into fresh text that
    // belongs to no object, and re-parses.
    let cached_on = (argv.len() == 2).then(|| argv[1]);
    // One literal word is compiled with the command.
    let words = interp.compiled_words(argv);
    let compiled = argv.len() == 2 && words.as_ref().is_some_and(|literal| literal[1]);
    let node = match parse_runtime_expr_cached(interp, cached_on, src, compiled) {
        Ok(node) => node,
        Err(e) => return raise_expr_parse_error(interp, src, &e),
    };
    let replaces = words.is_some() && interp.runtime_version() < tcl_dialect::TclVersion::V8_6;
    let saved = cached_on
        .and_then(|word| interp.arg_line(word))
        .and_then(|line| interp.push_cond_line_base(line));
    let mut ctx = InterpExprCtx::new(&mut *interp, src, compiled);
    if replaces && !compiled {
        ctx.place = ExpressionPlace::Replacing;
    }
    let result = crate::expr::eval_expr(&node, &mut ctx);
    let propagated = ctx.propagated;
    let propagated_code = ctx.propagated_code;
    if let Some(old) = saved {
        interp.restore_line_base(old);
    }
    match result {
        Ok(r) => {
            // `set_result` takes its own `+1`; `r` drops its reference after.
            interp.set_result(r.as_ptr());
            Code::Ok
        }
        // A propagated sub-eval code already set the interp result at the inner
        // command — preserve it (an error keeps its `::errorInfo`; a
        // `return`/`break`/`continue` keeps the substitution's value).
        Err(_) if propagated => {
            // Only a compiled operand is part of the command itself.
            if !compiled {
                interp.clear_error_logged();
            }
            propagated_code
        }
        Err(e) => raise_expr_error(interp, &node, &e, compiled),
    }
}

/// Raise `error`, which evaluating `node` failed with: where it is the error C
/// raises folding a constant operation of an expression `compiled` with its
/// command (from 8.5), its message already starts the trace, as C's does.
#[cfg(have_tommath)]
fn raise_expr_error(
    interp: &mut Interp,
    node: &tcl_syntax::expr::ExprNode,
    error: &crate::expr::ExprError,
    compiled: bool,
) -> Code {
    let folded = compiled
        && interp.runtime_version().raises_folded_expr_errors()
        && node.folded_operations().into_iter().any(|operation| {
            let mut ctx = InterpExprCtx::new(&mut *interp, "", true);
            matches!(crate::expr::eval_expr(operation, &mut ctx), Err(e) if e.msg == error.msg)
        });
    let code = match &error.code {
        Some(c) => interp.error_with_code(&error.msg, c),
        None => interp.set_error(&error.msg),
    };
    if folded {
        interp.start_error_info_at_message();
    }
    code
}

/// Evaluate `src` as a Tcl expression, returning the result object (owned — the
/// caller holds a `+1` and must release it) or the error `Code` (interp result =
/// message). Used where an argument "may be a valid expression" — e.g. `lseq`'s
/// numeric arguments (`SequenceIdentifyArgument`).
#[cfg(have_tommath)]
pub(crate) fn eval_expr_obj(interp: &mut Interp, src: &[u8]) -> Result<*mut TclObj, Code> {
    let Ok(s) = core::str::from_utf8(src) else {
        return Err(interp.set_error(b"expr operand is not valid UTF-8"));
    };
    let node = parse_runtime_expr(interp, s).map_err(|e| raise_expr_parse_error(interp, s, &e))?;
    let mut ctx = InterpExprCtx::new(&mut *interp, s, false);
    let result = crate::expr::eval_expr(&node, &mut ctx);
    let propagated = ctx.propagated;
    let propagated_code = ctx.propagated_code;
    match result {
        Ok(r) => Ok(r.into_raw()), // transfer the +1 to the caller
        Err(_) if propagated => Err(propagated_code),
        Err(e) => Err(raise_expr_error(interp, &node, &e, false)),
    }
}

/// Evaluate the condition object `cond` as a Tcl expression and coerce the result
/// to a boolean — the condition evaluator `if`/`while`/`for` share. `Err(code)`
/// carries the completion code (with the interp result already set to the error
/// message). A located-literal condition shifts the shared frame's `line_base` to
/// the condition word so a `[cmd]` substitution inside reports its file-absolute
/// line (TIP 280); the base is restored afterward. `compiled` says whether the
/// release compiles the command holding the condition.
#[cfg(have_tommath)]
pub(crate) fn eval_bool_expr(
    interp: &mut Interp,
    cond: *mut TclObj,
    compiled: bool,
) -> Result<bool, Code> {
    let src = obj_bytes(cond);
    let Ok(s) = core::str::from_utf8(&src) else {
        return Err(interp.set_error(b"expr operand is not valid UTF-8"));
    };
    let saved = match interp.arg_line(cond) {
        Some(line) => interp.push_cond_line_base(line),
        None => None,
    };
    let node = match parse_runtime_expr_cached(interp, Some(cond), s, false) {
        Ok(node) => node,
        Err(e) => {
            if let Some(old) = saved {
                interp.restore_line_base(old);
            }
            return Err(raise_expr_parse_error(interp, s, &e));
        }
    };
    let mut ctx = InterpExprCtx::new(&mut *interp, s, compiled);
    let turns = crate::expr::ExprCtx::turns_negated_jumps(&ctx);
    let (operand, negated) = tcl_syntax::expr::jump_operand(&node, turns);
    let result = if turns {
        crate::expr::eval_condition(operand, &mut ctx)
    } else {
        crate::expr::eval_expr(&node, &mut ctx)
    };
    let propagated = ctx.propagated;
    let propagated_code = ctx.propagated_code;
    if let Some(old) = saved {
        interp.restore_line_base(old);
    }
    match result {
        // The boolean-context refusal keeps its own `-errorcode` (tclsh:
        // `set x o; if {$x} {}` is `TCL VALUE NUMBER`, a NaN condition is
        // `TCL VALUE DOUBLE NAN`), exactly as the eval failure below does.
        Ok(r) => match crate::expr::to_bool(r.as_ptr()) {
            Ok(holds) => Ok(holds != negated),
            Err(e) => Err(match e.code {
                Some(c) => interp.error_with_code(&e.msg, &c),
                None => interp.set_error(&e.msg),
            }),
        },
        // A propagated sub-eval code unwinds the condition: an error keeps its
        // trace (no condition `expr` frame); a `return`/`break`/`continue` from a
        // `[cmd]` substitution carries that code out of the loop/`if`.
        Err(_) if propagated => {
            if !compiled && propagated_code == Code::Error {
                interp.clear_error_logged();
            }
            Err(propagated_code)
        }
        Err(e) => Err(raise_expr_error(interp, &node, &e, compiled)),
    }
}

/// Raise the parse error `error` of the expression `source`: from 8.5 with
/// the `(parsing expression "…")` frame `ParseExpr` adds, so the command
/// holding the expression logs itself as invoked from within.
#[cfg(have_tommath)]
fn raise_expr_parse_error(
    interp: &mut Interp,
    source: &str,
    error: &crate::expr::ExprError,
) -> Code {
    let code = match &error.code {
        Some(code) => interp.error_with_code(&error.msg, code),
        None => interp.set_error(&error.msg),
    };
    if !interp.runtime_version().parses_expressions_as_8_4() {
        let frame = tcl_syntax::expr::ExprSyntaxError::error_info_frame(source);
        let text = frame
            .trim_start_matches("\n    (")
            .strip_suffix(')')
            .unwrap_or(&frame);
        interp.append_frame_noline(text.as_bytes());
    }
    code
}

/// Parse an expression against the registry-owned surface for this
/// interpreter's emulated release. The parser deliberately runs over the
/// union grammar: a later-release operator is then rejected by the registry
/// with C Tcl's distinct `BAREWORD` diagnostic instead of becoming the parser's
/// generic raw fallback. Function calls remain open command-table lookups, so
/// user-defined `tcl::mathfunc` commands continue to work on every release.
#[cfg(have_tommath)]
fn parse_runtime_expr(
    interp: &Interp,
    source: &str,
) -> Result<tcl_syntax::expr::ExprNode, crate::expr::ExprError> {
    #[cfg(test)]
    crate::expr::note_expr_parse();
    let release = interp.runtime_version();
    let error = |message: String, code: Option<String>| match code {
        Some(code) => crate::expr::ExprError::from_parts(message.into_bytes(), code.into_bytes()),
        None => crate::expr::ExprError::from_bytes(message.into_bytes()),
    };
    // 8.4 parses with its own parser first, whose errors carry a code only
    // for a numeral it cannot read, and reads what it accepts as 8.4 does.
    let eight_four = release.parses_expressions_as_8_4();
    if eight_four {
        if let Err(refused) = tcl_syntax::expr::syntax_84::parse_tcl84(source) {
            return Err(error(
                refused.message,
                refused.error_code.map(str::to_owned),
            ));
        }
    }
    let node = tcl_syntax::expr::parse_expr(source, eight_four.then(|| release.dialect_name()));
    if matches!(node, tcl_syntax::expr::ExprNode::Raw { .. }) {
        // C's own reason for the failure, as `ParseExpr` words it, under the
        // emulated release's grammar.
        let diagnosis =
            tcl_syntax::expr::ExprSyntaxError::diagnose(source, Some(release.dialect_name()));
        return Err(error(
            diagnosis.message(source),
            diagnosis.error_code_in(release),
        ));
    }
    tcl_registry::expr_surface::RuntimeExprSurface::for_tcl_version(release)
        .validate(&node)
        .map_err(|surface| {
            error(
                surface.message(source),
                release
                    .tags_expression_parse_errors()
                    .then(|| surface.error_code().to_owned()),
            )
        })?;
    Ok(node)
}

/// [`parse_runtime_expr`] with the parsed, validated AST cached on the object
/// the expression text came from (`TCL_EXPR_TYPE`, [`crate::expr::cache_expr`]).
///
/// Without this the condition of every `if`/`while`/`for` iteration is re-lexed,
/// re-parsed, and re-validated from its text on every evaluation. `cached_on`
/// is `None` where the text belongs to no single object (a multi-word
/// `expr`), which simply re-parses. `compiled_result` is said of the word of
/// an `expr` the release compiles.
///
/// Only a *successful* parse is cached: an invalid expression must raise its
/// error on every evaluation, and caching a failure would need the message to be
/// replayed rather than recomputed.
#[cfg(have_tommath)]
fn parse_runtime_expr_cached(
    interp: &Interp,
    cached_on: Option<*mut TclObj>,
    source: &str,
    compiled_result: bool,
) -> Result<std::rc::Rc<tcl_syntax::expr::ExprNode>, crate::expr::ExprError> {
    let version = interp.runtime_version();
    let reading = crate::expr::ExprReading {
        version,
        result: compiled_result && version.raises_folded_expr_errors(),
    };
    if let Some(obj) = cached_on {
        if let Some(node) = crate::expr::cached_expr(obj, reading) {
            return Ok(node);
        }
    }
    let mut node = parse_runtime_expr(interp, source)?;
    if reading.result {
        node = crate::expr::keep_result_spellings(node, source, &|text| {
            tcl_syntax::expr::parse_expr(text, None)
        });
    }
    let node = std::rc::Rc::new(node);
    if let Some(obj) = cached_on {
        crate::expr::cache_expr(obj, reading, &node);
    }
    Ok(node)
}

#[cfg(test)]
mod tests {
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

    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?} → {:?}",
            String::from_utf8_lossy(src),
            String::from_utf8_lossy(&i.result_bytes())
        );
        i.result_bytes()
    }

    /// A loop's condition is parsed **once**, not once per iteration: the
    /// parsed AST caches on the condition object as `TCL_EXPR_TYPE`. A
    /// `parse_runtime_expr` call that re-lexed, re-parsed and re-validated
    /// the condition text on every evaluation would cost this repeatedly on
    /// every pass of a hot loop.
    #[cfg(have_tommath)]
    #[test]
    fn a_loop_condition_parses_once_for_the_whole_loop() {
        leak_free(|i| {
            crate::expr::reset_expr_parse_count();
            assert_eq!(ok(i, b"set n 0; while {$n < 20} { incr n }; set n"), b"20");
            assert_eq!(
                crate::expr::expr_parse_count(),
                1,
                "twenty-one condition evaluations, one parse"
            );
        });
    }

    /// The cached rep sits on the condition object, keeps its spelling, and is
    /// reused on the next evaluation of that same object.
    #[cfg(have_tommath)]
    #[test]
    fn a_condition_object_caches_its_ast_and_keeps_its_spelling() {
        leak_free(|i| {
            let cond = crate::obj::new_string_bytes(b"1 < 2");
            // SAFETY: the test owns this reference until it releases it below.
            unsafe { crate::obj::incr_ref_count(cond) };

            crate::expr::reset_expr_parse_count();
            assert_eq!(crate::builtins::eval_bool_expr(i, cond, true), Ok(true));
            assert_eq!(crate::expr::expr_parse_count(), 1);
            assert!(
                core::ptr::eq(crate::obj::obj_type_ptr(cond), &crate::expr::TCL_EXPR_TYPE),
                "the parse caches on the condition object"
            );
            assert_eq!(
                crate::interp::obj_bytes(cond),
                b"1 < 2",
                "the spelling survives the shimmer"
            );

            assert_eq!(crate::builtins::eval_bool_expr(i, cond, true), Ok(true));
            assert_eq!(
                crate::expr::expr_parse_count(),
                1,
                "the second evaluation reuses the cached AST"
            );

            // A shimmer to any other rep drops the cache, exactly like any
            // internal rep, and the next evaluation re-parses.
            assert_eq!(crate::list::list_length(cond), Ok(3));
            assert!(!core::ptr::eq(
                crate::obj::obj_type_ptr(cond),
                &crate::expr::TCL_EXPR_TYPE
            ));
            assert_eq!(crate::builtins::eval_bool_expr(i, cond, true), Ok(true));
            assert_eq!(crate::expr::expr_parse_count(), 2);

            // SAFETY: balances the reference taken above.
            unsafe { crate::obj::decr_ref_count(cond) };
        });
    }

    /// The cache records the release its registry validation ran under, so an
    /// embedder pinning another emulated Tcl re-validates rather than reusing an
    /// admission that release never granted.
    #[cfg(have_tommath)]
    #[test]
    fn a_cached_expression_is_revalidated_when_the_release_changes() {
        leak_free(|i| {
            let cond = crate::obj::new_string_bytes(b"1 < 2");
            // SAFETY: the test owns this reference until it releases it below.
            unsafe { crate::obj::incr_ref_count(cond) };

            crate::expr::reset_expr_parse_count();
            assert_eq!(crate::builtins::eval_bool_expr(i, cond, true), Ok(true));
            assert_eq!(crate::expr::expr_parse_count(), 1);

            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            assert_eq!(crate::builtins::eval_bool_expr(i, cond, true), Ok(true));
            assert_eq!(
                crate::expr::expr_parse_count(),
                2,
                "a release change stales the cached admission"
            );

            // SAFETY: balances the reference taken above.
            unsafe { crate::obj::decr_ref_count(cond) };
        });
    }

    #[test]
    fn raw_cr_escapes_match_tcl9() {
        leak_free(|i| {
            // TclParseBackslash only collapses backslash-LF. Raw CR and CRLF
            // handed to the parser remain data; brace words preserve the slash.
            assert_eq!(ok(i, b"set x \"a\\\rb\"; set x"), b"a\rb");
            assert_eq!(ok(i, b"set x \"a\\\r\nb\"; set x"), b"a\r\nb");
            assert_eq!(ok(i, b"set x {a\\\rb}; set x"), b"a\\\rb");
            assert_eq!(ok(i, b"set x \"a\\\nb\"; set x"), b"a b");
        });
    }

    #[test]
    fn subst_variables_commands_backslashes() {
        leak_free(|i| {
            ok(i, b"set x hello");
            assert_eq!(ok(i, b"subst {$x world}"), b"hello world");
            assert_eq!(ok(i, b"subst {[set x] world}"), b"hello world");
            // -nocommands leaves [ ] literal but still substitutes $x.
            assert_eq!(ok(i, b"subst -nocommands {$x [foo]}"), b"hello [foo]");
            // -novariables leaves $x literal.
            assert_eq!(ok(i, b"subst -novariables {$x}"), b"$x");
            // an unset variable is an error.
            assert_eq!(i.eval_str(b"subst {$nope}"), Code::Error);
            i.eval_str(b"unset -nocomplain x");
        });
    }

    #[test]
    fn subst_positive_switches_are_release_specific() {
        leak_free(|interp| {
            let script = br"set x value; subst -var -back {\t$x[set x]}";
            assert_eq!(interp.eval_str(script), Code::Error);
            interp.set_runtime_version(tcl_dialect::TclVersion::V9_1);
            assert_eq!(ok(interp, script), b"\tvalue[set x]");
            assert_eq!(
                interp.eval_str(b"subst -commands -novariables x"),
                Code::Error
            );
            assert_eq!(
                interp.result_bytes(),
                b"cannot combine positive and negative options"
            );
        });
    }

    #[test]
    fn interp_set_reads_and_writes_through_both_command_forms() {
        leak_free(|interp| {
            let script = b"interp create child; child eval {rename set oldset}; list [interp set child a(i) 42] [child set a(i)]";
            assert_eq!(interp.eval_str(script), Code::Error);
            interp.set_runtime_version(tcl_dialect::TclVersion::V9_1);
            ok(interp, b"interp delete child");
            assert_eq!(ok(interp, script), b"42 42");
        });
    }

    /// `subst`'s option words go through the one shared
    /// `tcl-cmd-core::prefix` matcher, so every miss is worded exactly as
    /// `Tcl_GetIndexFromObj` at flags `0` words it (`TclSubstOptions`,
    /// `tclCmdMZ.c:3341`): the empty word prefixes all three entries and is
    /// therefore `ambiguous`, not `bad`.
    #[test]
    fn subst_option_words_resolve_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be -nobackslashes, -nocommands, or -novariables";
        leak_free(|i| {
            assert_eq!(i.eval_str(b"subst {} abc"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous option \"\": {MUST}").as_bytes()
            );
            assert_eq!(i.eval_str(b"subst -no abc"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous option \"-no\": {MUST}").as_bytes()
            );
            assert_eq!(i.eval_str(b"subst -q abc"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("bad option \"-q\": {MUST}").as_bytes()
            );
            // Unique prefixes still resolve (subst-7.7).
            assert_eq!(ok(i, b"subst -nov {$x}"), b"$x");
            assert_eq!(ok(i, br"subst -nob {a\tb}"), br"a\tb");
            assert_eq!(ok(i, b"subst -noc {[cmd]}"), b"[cmd]");
        });
    }

    /// Tcl 8.6/9.0 (`Tcl_ParseVarName`, `generic/tclParse.c`) consumes the
    /// complete colon separator run before looking up an unbraced variable.
    #[test]
    fn subst_variable_colon_runs_match_tcl() {
        leak_free(|i| {
            ok(i, b"namespace eval a {}");
            ok(i, b"set ::a::b VALUE");
            ok(i, b"set ::a::arr(k) ARRAY");
            assert_eq!(
                ok(i, b"subst {$a:::b $::a:::b $a:::arr(k) $::a:::arr(k)}"),
                b"VALUE VALUE ARRAY ARRAY"
            );
            ok(i, b"namespace eval foo {}");
            ok(i, b"set ::foo::: EMPTY");
            assert_eq!(ok(i, b"subst {$foo:::}"), b"EMPTY");
            assert_eq!(i.eval_str(b"subst {$missing:::b}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't read \"missing:::b\": no such variable"
            );
        });
    }

    /// An unterminated `${…}` is `Tcl_ParseVarName`'s
    /// `missing close-brace for variable name` — **not** a name that runs to
    /// end-of-input, and not a literal `$`.
    ///
    /// A `.unwrap_or(len)` scan of the name would silently swallow the rest
    /// of the template (and, for `${a\`, drop the backslash and succeed
    /// where C errors). The scan reports
    /// [`tcl_lexer::BracedVarEnd::Unterminated`] instead, and the eval loop
    /// raises.
    ///
    /// The error is raised in evaluation order, so a `[...]` earlier in the
    /// same template has already run — verified against tclsh 8.6.16 and
    /// 9.0.4, which both leave the counter at 1.
    /// Templates are built with `binary format H*` so the *script* parser's own
    /// brace matching cannot reshape the bytes `subst` is handed — writing
    /// `subst {${abc}` instead makes the script parser hand over `${abc}`,
    /// which is a perfectly terminated reference and tests nothing.
    #[test]
    fn unterminated_braced_var_raises_missing_close_brace() {
        const MSG: &[u8] = b"missing close-brace for variable name";
        leak_free(|i| {
            for hex in [
                &b"247B616263"[..],   // `${abc`  — no closer at all
                &b"7A247B617B62"[..], // `z${a{b` — unbalanced `{`
                &b"247B615C"[..],     // `${a\`   — trailing lone backslash
            ] {
                let script = [b"subst [binary format H* ".as_ref(), hex, b"]"].concat();
                assert_eq!(i.eval_str(&script), Code::Error, "{hex:?}");
                assert_eq!(i.result_bytes(), MSG, "{hex:?}");
            }
            // A *closed* form still resolves normally: `${a{b}c}` under the
            // default 9.x nesting rule names the variable `a{b}c`.
            ok(i, b"set {a{b}c} WORLD");
            assert_eq!(
                ok(i, b"subst [binary format H* 247B617B627D637D]"),
                b"WORLD"
            );

            // Side effects before the bad `${` survive, as in C: `[incr c]${a{b`
            // leaves the counter at 1 on both tclsh 8.6.16 and 9.0.4.
            ok(i, b"set c 0");
            assert_eq!(
                i.eval_str(b"subst [binary format H* 5B696E637220635D247B617B62]"),
                Code::Error
            );
            assert_eq!(i.result_bytes(), MSG);
            assert_eq!(ok(i, b"set c"), b"1");
        });
    }

    /// A hand-rolled `starts_with` filter for `interp limit`'s option matcher
    /// could only ever say `bad option` (never `ambiguous`), and would
    /// hand-build its own `", or"` enumeration beside the one
    /// `prefix::choice_list_bytes` owns. Both come from
    /// `OptionTable::abbreviating` instead.
    ///
    /// Byte-checked against tclsh 8.6.16 and 9.0.4.
    #[test]
    fn interp_limit_option_words_resolve_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be -command, -granularity, -milliseconds, or -seconds";
        leak_free(|i| {
            ok(i, b"interp create i");
            // The empty word prefixes every entry ⇒ ambiguous, not bad.
            assert_eq!(i.eval_str(b"interp limit i time {}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous option \"\": {MUST}").as_bytes()
            );
            assert_eq!(i.eval_str(b"interp limit i time -"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous option \"-\": {MUST}").as_bytes()
            );
            // A word prefixing nothing is bad.
            assert_eq!(i.eval_str(b"interp limit i time -zz"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("bad option \"-zz\": {MUST}").as_bytes()
            );
            // A unique prefix still resolves.
            assert_eq!(i.eval_str(b"interp limit i time -sec 5"), Code::Ok);
        });
    }

    /// `interp debug`'s option word is a `Tcl_GetIndexFromObj`
    /// table whose noun is `debug option` (`debugTypes[]`, `tclInterp.c`), so
    /// `-f`/`-fr` abbreviate and the one-entry table never says `ambiguous`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   interp debug i {}     -> bad debug option "": must be -frame
    ///   interp debug i -x     -> bad debug option "-x": must be -frame
    ///   interp debug i -f     -> 0
    ///   interp debug i -fr 1  -> 1
    ///   i debug -f            -> 1   (after the latch)
    ///   i debug -x 1 2        -> wrong # args: should be "i debug ?-frame ?bool??"
    #[test]
    fn interp_debug_option_uses_c_noun_and_abbreviates() {
        leak_free(|i| {
            ok(i, b"interp create i");
            assert_eq!(i.eval_str(b"interp debug i {}"), Code::Error);
            assert_eq!(i.result_bytes(), b"bad debug option \"\": must be -frame");
            assert_eq!(i.eval_str(b"interp debug i -x"), Code::Error);
            assert_eq!(i.result_bytes(), b"bad debug option \"-x\": must be -frame");
            assert_eq!(ok(i, b"interp debug i -f"), b"0");
            assert_eq!(ok(i, b"interp debug i -fr 1"), b"1");
            assert_eq!(ok(i, b"i debug -f"), b"1");
            assert_eq!(i.eval_str(b"i debug -x 1 2"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"wrong # args: should be \"i debug ?-frame ?bool??\""
            );
        });
    }

    /// `interp limit`'s type word is `Tcl_GetIndexFromObj(…,
    /// "limit type", 0)` (`limitTypes[]`, `tclInterp.c`), so `c`/`t`
    /// abbreviate and the empty word — a prefix of both entries — is
    /// `ambiguous`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   interp limit i {} -> ambiguous limit type "": must be commands or time
    ///   interp limit i x  -> bad limit type "x": must be commands or time
    ///   interp limit i c  -> -command {} -granularity 1 -value {}
    ///   i limit {}        -> ambiguous limit type "": must be commands or time
    #[test]
    fn interp_limit_type_word_resolves_like_tcl_get_index_from_obj() {
        const MUST: &str = "must be commands or time";
        leak_free(|i| {
            ok(i, b"interp create i");
            assert_eq!(i.eval_str(b"interp limit i {}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous limit type \"\": {MUST}").as_bytes()
            );
            assert_eq!(i.eval_str(b"interp limit i x"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("bad limit type \"x\": {MUST}").as_bytes()
            );
            assert_eq!(
                ok(i, b"interp limit i c"),
                b"-command {} -granularity 1 -value {}"
            );
            assert_eq!(i.eval_str(b"i limit {}"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                format!("ambiguous limit type \"\": {MUST}").as_bytes()
            );
            assert_eq!(ok(i, b"i limit c"), b"-command {} -granularity 1 -value {}");
        });
    }

    #[test]
    fn unset_nocomplain_and_dashdash() {
        leak_free(|i| {
            // -nocomplain suppresses the no-such-variable error.
            assert_eq!(i.eval_str(b"unset -nocomplain nope"), Code::Ok);
            // without it, unsetting a missing var errors.
            assert_eq!(i.eval_str(b"unset alsonope"), Code::Error);
            // `--` ends options, so a var literally named -nocomplain is unset.
            ok(i, b"set -nocomplain 1");
            assert_eq!(i.eval_str(b"unset -- -nocomplain"), Code::Ok);
            assert_eq!(i.eval_str(b"info exists -nocomplain"), Code::Ok);
            assert_eq!(i.result_bytes(), b"0");
        });
    }
}
