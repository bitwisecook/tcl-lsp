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

//! `global` / `variable` / `upvar` — the variable-namespace side.
//!
//! All three install variable [`Link`](crate::frame::Link)s through the one
//! variable resolver ([`crate::vars`]) — the variable parallel of `rename`/
//! `interp alias` on the command side:
//!
//! - `global name…` links each `name`'s tail to the global var of that name
//!   (qualified names resolve in the global context, so `global ::a::x` links
//!   `x` → `::a::x`).
//! - `variable name ?value?…` links each tail to the *current* namespace's var
//!   (or the named one if qualified), optionally initialising it.
//! - `upvar ?level? otherVar localVar …` links `localVar` to `otherVar` as
//!   resolved in the variable context of a caller frame (`#N` absolute / `N`
//!   relative): that frame's locals, or its namespace for a `namespace eval`
//!   frame and for a qualified `otherVar`.
//!
//! At the global / `namespace eval` scope (no proc frame) `global`/`variable`
//! are no-ops for the link (the var already lives in the right namespace table);
//! `variable name value` still initialises the value. See `tclVar.c`
//! (`Tcl_GlobalObjCmd` / `Tcl_VariableObjCmd` / `Tcl_UpvarObjCmd`) and
//! `namespace-tree.md` §5.3 for the modelled semantics.

#[cfg(have_tommath)]
use tcl_cmd_core::error::{VarMiss, VarOp};
use tcl_syntax::naming::is_qualified;

use crate::frame::{split_array_ref, Link, VarHome};
use crate::interp::{error_code_list, obj_bytes, Code, Interp};
use crate::namespace::GLOBAL;
use crate::obj::TclObj;
use crate::vars::LinkConflict;

/// Register `global`, `variable`, `upvar` and `set`; also re-registers `incr`
/// where the numeric tower is linked, to fix its return value after a write
/// trace runs — see [`incr_cmd`].
/// The override pattern mirrors TclOO's own `variable` override in
/// `builtins::install` (installed later still wins; nothing registered
/// after this module re-registers `incr`).
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"global", global);
    interp.register_builtin(b"variable", variable);
    interp.register_builtin(b"upvar", upvar);
    interp.register_builtin(b"set", set_cmd);
    #[cfg(have_tommath)]
    interp.register_builtin(b"incr", incr_cmd);
}

// set / incr: return-after-trace
//
// C's `TclPtrSetVarIdx` (tclVar.c 9.0.4:2050-2065) stores the value, fires the
// write traces, and only *then* decides what to return: the cell's *current*
// value if it is still a defined scalar (a trace may have rewritten it), or an
// empty-string object if a trace changed the variable "in some gross way" —
// unset it, or turned it into an array. `incr` in `builtins.rs` instead
// echoes back the value it has just stored, which is also a use-after-free
// once a write trace replaces that same cell (the stored object's only
// reference is dropped from under it) — `store_var_result` (`interp.rs`,
// already used by `append`/`lappend`/`string insert` for the identical
// reason) closes both bugs at once by holding a protective reference across
// the store and reading the cell back afterward.
//
// Pinned against `tclsh9.0`/`tclsh8.6`:
//   proc w {n1 n2 op} {set ::x mangled}; trace add variable x write w
//   set x orig                                -> mangled
//   proc u {n1 n2 op} {unset ::x}; trace add variable y write u
//   set y orig                                -> "" (the trace unset it)
//   proc w {n1 n2 op} {set ::z mangled}; trace add variable z write w
//   incr z                                    -> mangled

/// `set varName ?newValue?` with the result and error state after traces.
pub(crate) fn set_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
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
            match interp.store_var_result(&base, elem.as_deref(), value) {
                Ok(()) => Code::Ok,
                Err(e) => {
                    let lookup = interp.variable_lookup(argv, 1, &base);
                    crate::builtins::split_store_error(
                        interp,
                        lookup,
                        &name,
                        &base,
                        elem.as_deref(),
                        e,
                    )
                }
            }
        }
        _ => interp.wrong_args(b"set varName ?newValue?"),
    }
}

/// `can't incr "name": variable is a constant` — duplicated from
/// `builtins::incr_constant_error` (module-private there); C checks this
/// before the read-modify-write, so no read trace fires.
#[cfg(have_tommath)]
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

/// The `incr` the command table actually holds: the trace-safe one wherever
/// the numeric tower is linked.
///
/// Compiled code must dispatch through this rather than naming
/// `builtins::incr` directly. `builtins::incr` calls `set_result(sum)` after
/// the write traces have run, so a trace that rewrites or unsets the cell can
/// drop the only reference to that fresh sum, a use-after-free that
/// `installed_incr`/[`incr_cmd`] fix for interpreted `incr`. A compiled
/// `incr` reaching `builtins::incr` directly would resurface it, and return
/// the pre-trace value.
pub(crate) fn installed_incr() -> fn(&mut Interp, &[*mut TclObj]) -> Code {
    #[cfg(have_tommath)]
    {
        incr_cmd
    }
    #[cfg(not(have_tommath))]
    {
        crate::builtins::incr
    }
}

/// `incr varName ?increment?` with the release's operand reads and a
/// trace-safe store.
#[cfg(have_tommath)]
fn incr_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 || argv.len() > 3 {
        return interp.wrong_args(b"incr varName ?increment?");
    }
    let name = obj_bytes(argv[1]);
    let (base, elem) = split_array_ref(&name);
    if let Some(c) = incr_constant_error(interp, &base, &elem, &name) {
        return c;
    }

    let increment = argv.get(2).copied();
    let version = interp.runtime_version();
    let classic = version.incr_reads_increment_first();
    if classic {
        if let Err((error, is_increment)) = crate::typed_value::incr_operands(None, increment) {
            return interp.report_incr_refusal(&error, is_increment);
        }
        // 8.4's bytecode looks a compiled local's element up before it reads
        // it, and says nothing about reading where there is no such array.
        let local_element = elem.is_some()
            && interp.compiles_locals()
            && interp
                .compiled_variable_words(argv)
                .is_some_and(|named| named[1])
            && !is_qualified(&base);
        if local_element && !interp.var_exists(&base) {
            return interp.report_variable_miss(
                VarOp::Read,
                &base,
                elem.as_deref(),
                VarMiss::NoSuchVariable,
            );
        }
    }
    let compiled = (classic || version >= tcl_dialect::TclVersion::V9_0)
        .then(|| interp.release_compiled_hook(argv))
        .flatten()
        .filter(|(hook, _)| *hook == tcl_registry::hooks::InlineCodegenHookId::Incr);
    let local_immediate = compiled.as_ref().and_then(|(_, literal)| {
        if version < tcl_dialect::TclVersion::V9_0
            || !interp.compiles_locals()
            || !literal[1]
            || elem.is_some()
            || is_qualified(&base)
        {
            return None;
        }
        let Some(increment) = increment else {
            return Some(1);
        };
        if !literal[2] {
            return None;
        }
        let text = obj_bytes(increment);
        let reader = tcl_syntax::number::reads::NumberRead::for_release(version);
        match reader.whole_integer(core::str::from_utf8(&text).ok()?)? {
            tcl_syntax::number::Number::Int(value) if (-127..=127).contains(&value) => Some(value),
            _ => None,
        }
    });
    let inline = ((classic && compiled.is_some()) || local_immediate.is_some())
        && !interp.incr_has_traces(&base, elem.as_deref(), classic);
    let cur = match interp.read_for_incr(argv, &base, elem.as_deref()) {
        Ok(cur) => cur,
        Err(code) => return code,
    };
    let narrow_classic_long = classic
        && !inline
        && cur
            .and_then(crate::typed_value::held_wide)
            .is_some_and(|value| {
                tcl_syntax::value::host_long_is_wide() || i32::try_from(value).is_ok()
            });
    if let Err((error, is_increment)) = crate::typed_value::incr_operands(cur, increment) {
        return interp.report_incr_refusal(&error, is_increment);
    }

    let direct = local_immediate.filter(|_| inline).and_then(|increment| {
        let current = crate::typed_value::wide_int(cur?).ok()?;
        Some((increment, current))
    });
    let sum = if let Some((increment, current)) = direct {
        crate::obj::new_wide_int_obj(current.wrapping_add(increment))
    } else {
        let one = crate::obj::new_wide_int_obj(1);
        let amount = increment.unwrap_or(one);
        let sum = tcl_syntax::value::ValueOps::int_add(interp, cur.as_ref(), &amount);
        crate::interp::drop_fresh(one);
        match sum {
            Ok(sum) => sum, // rc 0
            Err(error) => return interp.report_cmd_error(error.into()),
        }
    };
    let sum = if let Some(wide) = crate::typed_value::held_wide(sum).filter(|_| narrow_classic_long)
    {
        crate::interp::drop_fresh(sum);
        // 8.4's `TclPtrIncrVar` stores an existing C long with `Tcl_SetIntObj`.
        #[expect(clippy::cast_possible_truncation, reason = "C's `(int)` of a `long`")]
        let narrowed = wide as i32;
        crate::obj::new_wide_int_obj(i64::from(narrowed))
    } else {
        sum
    };

    match interp.store_var_result(&base, elem.as_deref(), sum) {
        Ok(()) => Code::Ok,
        Err(e) => {
            let lookup = interp.variable_lookup(argv, 1, &base);
            crate::builtins::split_store_error(interp, lookup, &name, &base, elem.as_deref(), e)
        }
    }
}

/// `can't <verb> "<name>": parent namespace doesn't exist` — the qualified-into-
/// a-missing-namespace error (verb is `define` for `variable`, `access` for
/// `global`/`upvar`).
pub(crate) fn no_namespace(interp: &mut Interp, verb: &[u8], name: &[u8]) -> Code {
    let mut m = b"can't ".to_vec();
    m.extend_from_slice(verb);
    m.extend_from_slice(b" \"");
    m.extend_from_slice(name);
    m.extend_from_slice(b"\": parent namespace doesn't exist");
    let mut error_code = b"TCL LOOKUP VARNAME ".to_vec();
    error_code.extend_from_slice(&split_array_ref(name).0);
    interp.error_with_code(&m, &error_code)
}

fn inverted_upvar(interp: &mut Interp, local: &[u8]) -> Code {
    let mut message = b"bad variable name \"".to_vec();
    message.extend_from_slice(local);
    message.extend_from_slice(
        b"\": can't create namespace variable that refers to procedure variable",
    );
    interp.error_with_code(&message, b"TCL UPVAR INVERTED")
}

// global

/// `global varName ?varName ...?` — link each name's tail to the global of that
/// name (resolved in the global namespace context).
fn global(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // Without a name it does nothing from 8.6 (TIP 323).
    if argv.len() < 2 && interp.runtime_version() < tcl_dialect::TclVersion::V8_6 {
        return interp.set_error(b"wrong # args: should be \"global varName ?varName ...?\"");
    }
    // Outside a procedure it does nothing.
    let names = if interp.in_proc() { &argv[1..] } else { &[] };
    for &a in names {
        let name = obj_bytes(a);
        let Some((ns, tail)) = interp.resolve_var_target(GLOBAL, &name) else {
            return no_namespace(interp, b"access", &name);
        };
        let (base, elem) = split_array_ref(&tail);
        let link = Link {
            home: VarHome::Namespace(ns),
            name: base,
            elem,
        };
        if let Err(code) = link_local(interp, link, &name, &tail) {
            return code;
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

// variable

/// `variable ?name value ...? name ?value?` — declare/link namespace variables,
/// initialising those given a value. The trailing name may omit its value.
pub(crate) fn variable(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // Without a name it does nothing from 8.6 (TIP 323).
    if argv.len() < 2 && interp.runtime_version() < tcl_dialect::TclVersion::V8_6 {
        return interp
            .set_error(b"wrong # args: should be \"variable ?name value...? name ?value?\"");
    }
    let current = interp.current_ns();
    let mut i = 1;
    while i < argv.len() {
        let name = obj_bytes(argv[i]);
        let Some((ns, tail)) = interp.resolve_var_target(current, &name) else {
            return no_namespace(interp, b"define", &name);
        };
        // A `variable` may not name an array element (C's `TclObjLookupVarEx`
        // rejects an `arr(elem)` target).
        if crate::frame::split_array_ref(&tail).1.is_some() {
            let mut m = b"can't define \"".to_vec();
            m.extend_from_slice(&name);
            m.extend_from_slice(b"\": name refers to an element in an array");
            return interp.set_error(&m);
        }
        interp.declare_variable(ns, &tail);
        // Only a procedure gets a link, which a value is then written through.
        let written = if interp.in_proc() {
            if let Some(conflict) = interp.variable_conflict(ns, &tail, &tail) {
                return link_error(interp, &conflict, &tail);
            }
            interp.make_variable(ns, &tail);
            &tail
        } else {
            &name
        };
        if let Some(&value) = argv.get(i + 1) {
            if let Err(e) = interp.var_set(written, value) {
                return crate::builtins::var_error(interp, &name, e);
            }
        }
        i += 2;
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

// upvar

/// `upvar ?level? otherVar localVar ?otherVar localVar ...?` — link each
/// `localVar` in the current frame to `otherVar`. The optional level is `#N`
/// (absolute) or `N` (relative, default `1`); the chosen frame supplies the
/// variable and namespace context for `otherVar`.
fn upvar(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let usage = b"upvar ?level? otherVar localVar ?otherVar localVar ...?";
    if argv.len() < 3 {
        return interp.wrong_args(usage);
    }
    // A level is present iff the arg count is even (cmd + level + pairs); else
    // the default relative level 1 applies and the pairs start at argv[1].
    let has_level = argv.len() % 2 == 0;
    let pairs_start = if has_level { 2 } else { 1 };
    if argv.len() - pairs_start < 2 {
        return interp.wrong_args(usage);
    }
    // C resolves the level before any pair, so a bad one fails even when every
    // other-var is qualified; a word that is not a level at all is a bad level
    // here, where `uplevel` would take it as the command.
    let level_word = has_level.then(|| argv[1]);
    let level = match frame_level(interp, level_word) {
        Ok(FrameLevel::Named(level)) => level,
        Ok(FrameLevel::Default(level)) if !has_level => level,
        Ok(FrameLevel::Default(_)) => return bad_level(interp, &obj_bytes(argv[1])),
        Err(code) => return code,
    };
    let relative_here = level == interp.current_level()
        && level_word.is_some_and(|word| !obj_bytes(word).starts_with(b"#"));

    let mut i = pairs_start;
    while i + 1 < argv.len() {
        let other = obj_bytes(argv[i]);
        let local = obj_bytes(argv[i + 1]);
        let Some(link) = interp.upvar_target_at(level, relative_here, &other) else {
            return no_namespace(interp, b"access", &other);
        };
        if interp.runtime_version().upvar_refuses_orphaned_target()
            && interp.upvar_targets_orphan(&link, &local)
        {
            return inverted_upvar(interp, &local);
        }
        if let Err(code) = link_local(interp, link, &other, &local) {
            return code;
        }
        i += 2;
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// Make `local` a link to `link`, written `other`, as `upvar` does, or report
/// why it can't be.
pub(crate) fn link_local(
    interp: &mut Interp,
    link: Link,
    other: &[u8],
    local: &[u8],
) -> Result<(), Code> {
    if interp.element_of_non_array(&link) {
        let message = [b"can't access \"", other, b"\": variable isn't array"].concat();
        let code = error_code_list(&[b"TCL", b"LOOKUP", b"VARNAME", &split_array_ref(other).0]);
        return Err(interp.error_with_code(&message, &code));
    }
    // C resolves the other-variable first, then rejects a namespace alias
    // to a procedure cell before inspecting the alias's element shape or
    // parent namespace (`TCL UPVAR INVERTED`).
    if interp.upvar_would_invert(&link, local) {
        return Err(inverted_upvar(interp, local));
    }
    // 8.4 makes a variable whose whole name is `a(k)`, which no element access
    // reaches.
    if interp.runtime_version() >= tcl_dialect::TclVersion::V8_5
        && split_array_ref(local).1.is_some()
    {
        let mut m = b"bad variable name \"".to_vec();
        m.extend_from_slice(local);
        m.extend_from_slice(b"\": can't create a scalar variable that looks like an array element");
        return Err(interp.error_with_code(&m, b"TCL UPVAR LOCAL_ELEMENT"));
    }
    // A qualified local name (`ns::lnk`) creates a namespace link variable
    // rather than a frame local; its namespace must exist.
    let installed = if is_qualified(local) {
        match interp.resolve_var_target(interp.current_ns(), local) {
            Some((target_ns, tail)) => interp.make_upvar_in(target_ns, &tail, link),
            None => return Err(no_namespace(interp, b"create", local)),
        }
    } else {
        interp.make_upvar(link, local)
    };
    installed.map_err(|conflict| link_error(interp, &conflict, local))
}

/// Report that `local` may not become a link. 8.5 sets no error code.
pub(crate) fn link_error(interp: &mut Interp, conflict: &LinkConflict, local: &[u8]) -> Code {
    let (message, code): (_, &[u8]) = match conflict {
        LinkConflict::Itself => (
            b"can't upvar from variable to itself".to_vec(),
            b"TCL UPVAR SELF",
        ),
        LinkConflict::Traced => (
            [b"variable \"", local, b"\" has traces: can't use for upvar"].concat(),
            b"TCL UPVAR TRACED",
        ),
        LinkConflict::Exists => (
            [b"variable \"", local, b"\" already exists"].concat(),
            b"TCL UPVAR EXISTS",
        ),
    };
    interp.error_with_code(&message, code)
}

pub(crate) use tcl_cmd_core::frame::FrameLevel;

/// Resolve a `?level?` word as C's `TclObjGetFrame` does
/// ([`tcl_cmd_core::frame::frame_level`]), raising `bad level`
/// (`TCL LOOKUP LEVEL`) when it names no frame.
pub(crate) fn frame_level(
    interp: &mut Interp,
    word: Option<*mut TclObj>,
) -> Result<FrameLevel, Code> {
    let current = interp.current_level();
    tcl_cmd_core::frame::frame_level(interp, word.as_ref(), current).map_err(|bad| {
        let spec = match (bad, word) {
            (tcl_cmd_core::frame::BadLevel::Word, Some(word)) => obj_bytes(word),
            _ => b"1".to_vec(),
        };
        bad_level(interp, &spec)
    })
}

/// `bad level "…"`, with the `TCL LOOKUP LEVEL` code C sets beside it.
pub(crate) fn bad_level(interp: &mut Interp, spec: &[u8]) -> Code {
    let mut m = b"bad level \"".to_vec();
    m.extend_from_slice(spec);
    m.push(b'"');
    let word = String::from_utf8_lossy(spec);
    let code = tcl_syntax::list::join_list(["TCL", "LOOKUP", "LEVEL", &word]);
    interp.error_with_code(&m, code.as_bytes())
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

    #[test]
    fn variable_in_namespace_eval_initialises_ns_var() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"namespace eval a { variable v 10 }"), Code::Ok);
            assert_eq!(i.eval_str(b"set ::a::v"), Code::Ok);
            assert_eq!(i.result_bytes(), b"10");
            // multiple name/value pairs + a trailing declare-only name.
            assert_eq!(
                i.eval_str(b"namespace eval a { variable m1 1 m2 2 q }"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"set ::a::m1"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            assert_eq!(i.eval_str(b"set ::a::m2"), Code::Ok);
            assert_eq!(i.result_bytes(), b"2");
            // `q` was declared without a value → still unset.
            assert_eq!(i.eval_str(b"set ::a::q"), Code::Error);
            i.eval_str(b"unset ::a::v ::a::m1 ::a::m2");
        });
    }

    #[test]
    fn upvar_relative_zero_in_namespace_eval_aliases_ns_var() {
        // `upvar 0 Option(-x) alias` inside `namespace eval` links the alias to
        // the *namespace* array element (not the global frame). tcltest relies
        // on this for its option/accessor machinery.
        leak_free(|i| {
            assert_eq!(
                i.eval_str(
                    b"namespace eval foo { variable Opt; set Opt(-x) 5; upvar 0 Opt(-x) a; set a }"
                ),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"5");
            // a write through the alias reaches the array element.
            i.eval_str(b"namespace eval foo { set a 9 }");
            assert_eq!(i.eval_str(b"set ::foo::Opt(-x)"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9");
            // a scalar alias too.
            assert_eq!(
                i.eval_str(b"namespace eval bar { variable r 1; upvar 0 r s; set s }"),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"1");
            i.eval_str(b"unset -nocomplain ::foo::Opt ::bar::r");
        });
    }

    #[test]
    fn relative_upvar_zero_keeps_a_hidden_invocation_namespace() {
        // `invokehidden -namespace` changes the namespace without pushing a
        // frame, so a relative-zero target resolves in that namespace.
        leak_free(|i| {
            let code = i.eval_str(
                b"set child [interp create]
                  $child eval {namespace eval ns {set v scoped}; set v root}
                  $child hide upvar
                  $child invokehidden -namespace ::ns upvar 0 v link
                  set seen [$child eval {namespace eval ::ns {set link}}]
                  interp delete $child
                  set seen",
            );
            assert_eq!(code, Code::Ok, "{:?}", i.result_bytes());
            assert_eq!(i.result_bytes(), b"scoped");
        });
    }

    #[test]
    fn variable_qualified_target() {
        leak_free(|i| {
            i.eval_str(b"namespace eval a {}");
            // `variable ::a::x 5` from the global scope declares in ::a.
            assert_eq!(i.eval_str(b"variable ::a::x 5"), Code::Ok);
            assert_eq!(i.eval_str(b"set ::a::x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            // Outside a procedure no link named `x` is made.
            assert_eq!(i.eval_str(b"set x"), Code::Error);
            i.eval_str(b"unset ::a::x");
        });
    }

    #[test]
    fn variable_into_missing_namespace_errors() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"variable ::nosuch::x 1"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't define \"::nosuch::x\": parent namespace doesn't exist"
            );
        });
    }

    #[test]
    fn global_is_noop_at_top_level() {
        leak_free(|i| {
            // `global g` at global scope must not loop / error; the var is plain.
            assert_eq!(i.eval_str(b"global g"), Code::Ok);
            assert_eq!(i.eval_str(b"set g 1"), Code::Ok);
            assert_eq!(i.eval_str(b"set ::g"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            i.eval_str(b"unset ::g");
        });
    }

    #[test]
    fn upvar_at_global_links_to_namespace_var() {
        leak_free(|i| {
            i.eval_str(b"namespace eval a { variable x 5 }");
            // `upvar #0 ::a::x y` at global scope, no proc frame.
            assert_eq!(i.eval_str(b"upvar #0 ::a::x y"), Code::Ok);
            assert_eq!(i.result_bytes(), b""); // upvar returns empty
            assert_eq!(i.eval_str(b"set y"), Code::Ok);
            assert_eq!(i.result_bytes(), b"5");
            // write through the link reaches the namespace var
            assert_eq!(i.eval_str(b"set y 99"), Code::Ok);
            assert_eq!(i.eval_str(b"set ::a::x"), Code::Ok);
            assert_eq!(i.result_bytes(), b"99");
            i.eval_str(b"unset ::a::x");
        });
    }

    #[test]
    fn upvar_errors() {
        leak_free(|i| {
            // bad level (no caller above global).
            assert_eq!(i.eval_str(b"upvar #5 foo bar"), Code::Error);
            assert_eq!(i.result_bytes(), b"bad level \"#5\"");
            // qualified other-var into a missing namespace.
            assert_eq!(i.eval_str(b"upvar #0 ::nosuch::z w"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"can't access \"::nosuch::z\": parent namespace doesn't exist"
            );
        });
    }

    /// The resolver classifies both homes before command-level validation:
    /// namespace aliases may not retain procedure cells, while the missing
    /// parent and element-name paths retain Tcl's distinct error codes.
    #[test]
    fn upvar_validates_semantic_homes_and_error_precedence() {
        leak_free(|i| {
            assert_eq!(
                i.eval_str(b"namespace eval x { variable ok READY }"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"upvar #0 ::x::ok top"), Code::Ok);
            assert_eq!(i.eval_str(b"set top"), Code::Ok);
            assert_eq!(i.result_bytes(), b"READY");

            assert_eq!(
                i.eval_str(
                    b"proc inverted {} { set proc_local 1; upvar 0 proc_local ::x::link(k) }"
                ),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"inverted"), Code::Error);
            assert_eq!(
                i.result_bytes(),
                b"bad variable name \"::x::link(k)\": can't create namespace variable that refers to procedure variable"
            );
            assert_eq!(i.eval_str(b"set ::errorCode"), Code::Ok);
            assert_eq!(i.result_bytes(), b"TCL UPVAR INVERTED");

            for (script, message, code) in [
                (
                    &b"upvar #0 ::missing::x local"[..],
                    &b"can't access \"::missing::x\": parent namespace doesn't exist"[..],
                    &b"TCL LOOKUP VARNAME ::missing::x"[..],
                ),
                (
                    b"upvar #0 x ::missing::local",
                    b"can't create \"::missing::local\": parent namespace doesn't exist",
                    b"TCL LOOKUP VARNAME ::missing::local",
                ),
                (
                    b"upvar #0 x local(k)",
                    b"bad variable name \"local(k)\": can't create a scalar variable that looks like an array element",
                    b"TCL UPVAR LOCAL_ELEMENT",
                ),
            ] {
                assert_eq!(i.eval_str(script), Code::Error, "{script:?}");
                assert_eq!(i.result_bytes(), message, "{script:?}");
                assert_eq!(i.eval_str(b"set ::errorCode"), Code::Ok, "{script:?}");
                assert_eq!(i.result_bytes(), code, "{script:?}");
            }
            i.eval_str(b"unset -nocomplain ::x::ok ::x::link top");
        });
    }

    /// The 8.x namespace-scope fallback to global, off by default (9.0 /
    /// TIP 278) and on for an 8.x runtime version — tclsh 8.6/9.0-pinned
    /// (reads fall back, writes hit the global, a `variable` declaration
    /// blocks it, and `info exists` / `unset` agree).
    #[test]
    fn ns_scope_unqualified_falls_back_to_global_only_under_8x() {
        // Default (9.0): no fallback anywhere.
        leak_free(|i| {
            i.eval_str(b"set g GLOBAL");
            assert_eq!(i.eval_str(b"namespace eval foo { set g }"), Code::Error);
            assert_eq!(
                i.eval_str(b"namespace eval foo { set g WRITTEN }"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"set ::foo::g"), Code::Ok);
            assert_eq!(i.result_bytes(), b"WRITTEN");
            assert_eq!(i.eval_str(b"set ::g"), Code::Ok);
            assert_eq!(i.result_bytes(), b"GLOBAL");
            assert_eq!(i.eval_str(b"namespace eval q { info exists g }"), Code::Ok);
            assert_eq!(i.result_bytes(), b"0");
            i.eval_str(b"unset -nocomplain ::g ::foo::g");
        });
        // 8.x: reads fall back, writes reach the global, declared names block.
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            i.eval_str(b"set g GLOBAL");
            assert_eq!(i.eval_str(b"namespace eval foo { set g }"), Code::Ok);
            assert_eq!(i.result_bytes(), b"GLOBAL");
            assert_eq!(
                i.eval_str(b"namespace eval foo { set g WRITTEN }"),
                Code::Ok
            );
            assert_eq!(i.eval_str(b"info exists ::foo::g"), Code::Ok);
            assert_eq!(i.result_bytes(), b"0", "the write must reach the global");
            assert_eq!(i.eval_str(b"set ::g"), Code::Ok);
            assert_eq!(i.result_bytes(), b"WRITTEN");
            assert_eq!(i.eval_str(b"namespace eval q { info exists g }"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            // A declared-but-unset `variable` blocks the fallback.
            i.eval_str(b"set v GLOBALV");
            assert_eq!(
                i.eval_str(b"namespace eval bar { variable v; set v }"),
                Code::Error,
                "a declared-but-unset `variable` blocks the fallback"
            );
            // With neither cell present, a write creates in the namespace.
            assert_eq!(i.eval_str(b"namespace eval foo { set fresh NS }"), Code::Ok);
            assert_eq!(i.eval_str(b"info exists ::foo::fresh"), Code::Ok);
            assert_eq!(i.result_bytes(), b"1");
            i.eval_str(b"unset -nocomplain ::g ::v ::foo::fresh ::bar::v");
        });
    }

    /// The gate is selected by the emulated *release*, not by a caller
    /// remembering which side of 9.0 the fallback lives on
    /// (`set_runtime_version`).
    ///
    /// Both directions, for every modelled release: 8.4/8.5/8.6 fall back and
    /// 9.0/9.1 do not, and each release's *opposite* behaviour must not hold.
    #[test]
    fn the_fallback_is_selected_by_the_emulated_release() {
        use tcl_dialect::TclVersion as V;
        for (version, falls_back) in [
            (V::V8_4, true),
            (V::V8_5, true),
            (V::V8_6, true),
            (V::V9_0, false),
            (V::V9_1, false),
        ] {
            leak_free(|i| {
                i.set_runtime_version(version);
                i.eval_str(b"set g GLOBAL");
                let read = i.eval_str(b"namespace eval foo { set g }");
                if falls_back {
                    assert_eq!(read, Code::Ok, "{version:?} must fall back on read");
                    assert_eq!(i.result_bytes(), b"GLOBAL", "{version:?}");
                } else {
                    assert_eq!(read, Code::Error, "{version:?} must NOT fall back");
                }
                // A write either reaches the global (8.x) or creates a fresh
                // namespace variable and leaves the global alone (9.x).
                assert_eq!(i.eval_str(b"namespace eval foo { set g W }"), Code::Ok);
                assert_eq!(i.eval_str(b"info exists ::foo::g"), Code::Ok);
                assert_eq!(
                    i.result_bytes(),
                    if falls_back { b"0" } else { b"1" },
                    "{version:?}: namespace variable creation"
                );
                assert_eq!(i.eval_str(b"set ::g"), Code::Ok);
                assert_eq!(
                    i.result_bytes(),
                    if falls_back {
                        &b"W"[..]
                    } else {
                        &b"GLOBAL"[..]
                    },
                    "{version:?}: the global's value"
                );
                i.eval_str(b"unset -nocomplain ::g ::foo::g");
            });
        }
    }

    /// `set_runtime_version` re-derives the release-reporting globals, so
    /// `info patchlevel` answers for the emulated release — and does so
    /// without `--init`, because C sets them in `Tcl_CreateInterp`
    /// (`generic/tclBasic.c:1346`), not `Tcl_Init`.
    #[test]
    fn the_emulated_release_is_reported_without_init() {
        leak_free(|i| {
            assert_eq!(i.eval_str(b"info patchlevel"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9.0.5", "the 9.0 default");
            assert_eq!(i.eval_str(b"set ::tcl_version"), Code::Ok);
            assert_eq!(i.result_bytes(), b"9.0");
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            assert_eq!(i.eval_str(b"info patchlevel"), Code::Ok);
            assert_eq!(i.result_bytes(), b"8.6.19");
            assert_eq!(i.eval_str(b"set ::tcl_version"), Code::Ok);
            assert_eq!(i.result_bytes(), b"8.6");
        });
    }

    /// The rule governs *relative variable resolution*, so it reaches every
    /// command that resolves a relative name — not just the `append` the
    /// issue was filed on.  tclsh 8.6.16/9.0.4-pinned.
    #[test]
    fn the_fallback_governs_every_relative_name_resolution() {
        // 8.x: each command reaches the global.
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            i.eval_str(b"set a foo; set l a; set c 1; array set A {k v}");
            i.eval_str(b"namespace eval n { append a baz; lappend l b; incr c; set A(k) NEW }");
            for (expr, want) in [
                (&b"set ::a"[..], &b"foobaz"[..]),
                (b"set ::l", b"a b"),
                (b"set ::c", b"2"),
                (b"array get ::A", b"k NEW"),
            ] {
                assert_eq!(i.eval_str(expr), Code::Ok);
                assert_eq!(
                    i.result_bytes(),
                    want,
                    "8.6: {}",
                    String::from_utf8_lossy(expr)
                );
            }
            // `unset` and `$`-substitution follow the same rule.
            assert_eq!(i.eval_str(b"namespace eval n { unset a }"), Code::Ok);
            assert_eq!(i.eval_str(b"info exists ::a"), Code::Ok);
            assert_eq!(i.result_bytes(), b"0", "8.6: unset reaches the global");
            assert_eq!(i.eval_str(b"namespace eval n { set x \"<$l>\" }"), Code::Ok);
            assert_eq!(i.result_bytes(), b"<a b>");
            i.eval_str(b"unset -nocomplain ::a ::l ::c ::A ::n::x");
        });
        // 9.0: none of them do — each binds in the namespace instead.
        leak_free(|i| {
            i.eval_str(b"set a foo; set l a; set c 1");
            i.eval_str(b"namespace eval n { append a baz; lappend l b; incr c }");
            for (expr, want) in [
                (&b"set ::a"[..], &b"foo"[..]),
                (b"set ::l", b"a"),
                (b"set ::c", b"1"),
                (b"set ::n::a", b"baz"),
            ] {
                assert_eq!(i.eval_str(expr), Code::Ok);
                assert_eq!(
                    i.result_bytes(),
                    want,
                    "9.0: {}",
                    String::from_utf8_lossy(expr)
                );
            }
            assert_eq!(
                i.eval_str(b"namespace eval n { unset nosuch }"),
                Code::Error,
                "9.0: no fallback for unset"
            );
            assert_eq!(
                i.eval_str(b"namespace eval n2 { set x \"<$l>\" }"),
                Code::Error,
                "9.0: no fallback for $-substitution"
            );
            i.eval_str(b"unset -nocomplain ::a ::l ::c");
        });
    }

    /// "Current, then global" — never the intermediate parents — and an
    /// existing namespace variable shadows the global in *both* releases.
    #[test]
    fn the_fallback_never_walks_intermediate_parents() {
        for version in [tcl_dialect::TclVersion::V8_6, tcl_dialect::TclVersion::V9_0] {
            leak_free(|i| {
                i.set_runtime_version(version);
                // A parent namespace's variable is never found from a child.
                i.eval_str(b"namespace eval P { variable pv PARENT }");
                assert_eq!(
                    i.eval_str(b"namespace eval P { namespace eval C { set pv } }"),
                    Code::Error,
                    "{version:?}: parents are never searched"
                );
                // An existing namespace variable shadows the global.
                i.eval_str(b"set sh GLOBAL");
                i.eval_str(b"namespace eval S { variable sh NS }");
                assert_eq!(i.eval_str(b"namespace eval S { set sh }"), Code::Ok);
                assert_eq!(i.result_bytes(), b"NS", "{version:?}: shadowing");
                i.eval_str(b"unset -nocomplain ::sh ::S::sh ::P::pv");
            });
        }
        // Nesting depth is irrelevant to the fallback: a deeply nested
        // namespace still reaches the *global* under 8.x.
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            i.eval_str(b"set deep G");
            assert_eq!(
                i.eval_str(
                    b"namespace eval a { namespace eval b { namespace eval c { set deep } } }"
                ),
                Code::Ok
            );
            assert_eq!(i.result_bytes(), b"G");
            i.eval_str(b"unset -nocomplain ::deep");
        });
    }

    /// `namespace upvar` is an explicit link, so the fallback never applies to
    /// it in either release.  (Covered here rather than in `tcl-vm`'s
    /// cross-version suite: that VM's `namespace` ensemble has no `upvar`
    /// subcommand yet.)
    #[test]
    fn namespace_upvar_is_explicit_in_both_releases() {
        for version in [tcl_dialect::TclVersion::V8_6, tcl_dialect::TclVersion::V9_0] {
            leak_free(|i| {
                i.set_runtime_version(version);
                i.eval_str(b"set g G");
                assert_eq!(
                    i.eval_str(b"namespace eval n { namespace upvar :: g z; set z }"),
                    Code::Ok
                );
                assert_eq!(i.result_bytes(), b"G", "{version:?}");
                i.eval_str(b"unset -nocomplain ::g ::n::z");
            });
        }
    }

    /// Each interpreter owns its own global namespace, so the fallback
    /// resolves per-interp — a child never reaches its parent's global.
    #[test]
    fn the_fallback_resolves_per_interpreter() {
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            i.eval_str(b"set g PARENT");
            i.eval_str(b"interp create kid");
            i.eval_str(b"kid eval {set g KID}");
            assert_eq!(
                i.eval_str(b"kid eval {namespace eval n { set g }}"),
                Code::Ok
            );
            assert_eq!(
                i.result_bytes(),
                b"KID",
                "the child falls back to its OWN global, not the parent's"
            );
            assert_eq!(i.eval_str(b"set ::g"), Code::Ok);
            assert_eq!(
                i.result_bytes(),
                b"PARENT",
                "the parent's global is untouched"
            );
            i.eval_str(b"interp delete kid");
            i.eval_str(b"unset -nocomplain ::g");
        });
    }

    /// The user-visible consequence of getting resolution wrong: a trace must
    /// fire on the variable an access *resolves to*, whatever spelling either
    /// side used.
    #[test]
    fn traces_fire_on_the_resolved_variable_not_the_spelling() {
        // A qualified registration must catch an unqualified access, and vice
        // versa — independent of the fallback (this is the 9.0 default).
        leak_free(|i| {
            i.eval_str(b"proc log {n1 n2 op} { lappend ::fired $n1:$op }");
            i.eval_str(b"set ::fired {}");
            i.eval_str(b"set a1 foo; trace add variable ::a1 write log; set a1 X");
            i.eval_str(b"set a2 foo; trace add variable a2 write log; set ::a2 X");
            assert_eq!(i.eval_str(b"set ::fired"), Code::Ok);
            // `name1` is the *access* spelling, not the resolved name: C
            // hands the callback the caller's `part1` unchanged
            // (`TclCallVarTraces`). tclsh 8.6.16/9.0.4 both print
            // `a1:write ::a2:write` for this sheet.
            assert_eq!(
                i.result_bytes(),
                b"a1:write ::a2:write",
                "both spellings must fire"
            );
            i.eval_str(b"unset -nocomplain ::fired ::a1 ::a2");
        });
        // Under the 8.x fallback the write reaches the GLOBAL, so the global's
        // trace must fire — and so must its unset trace, which needs the key
        // resolved *before* the variable is removed.
        leak_free(|i| {
            i.set_runtime_version(tcl_dialect::TclVersion::V8_6);
            i.eval_str(b"proc log {n1 n2 op} { lappend ::fired $n1:$op }");
            i.eval_str(b"set ::fired {}");
            i.eval_str(b"set g foo");
            i.eval_str(b"trace add variable g write log");
            i.eval_str(b"trace add variable g unset log");
            i.eval_str(b"namespace eval n { set g X }");
            i.eval_str(b"namespace eval n { unset g }");
            assert_eq!(i.eval_str(b"set ::fired"), Code::Ok);
            assert_eq!(
                i.result_bytes(),
                b"g:write g:unset",
                "a write and an unset through the fallback fire the global's traces"
            );
            i.eval_str(b"unset -nocomplain ::fired");
        });
    }
}
