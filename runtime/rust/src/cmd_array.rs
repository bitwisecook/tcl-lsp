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

//! `array` — the array-variable ensemble (toward running tcltest; used ~30×).
//! C ref `tclVar.c` (`Tcl_ArrayObjCmd`). Operates on the array variables the
//! frame/namespace var tables already hold (`a(key)`).
//!
use tcl_cmd_core::array::{self, search};
use tcl_cmd_core::{VarMiss, VarOp};
use tcl_registry::release_compilation::{compiles_array_set, CompileWord};
use tcl_registry::{ArgRole, InvocationWord, InvocationWords};

use crate::frame::{split_array_ref, VarError};
use crate::interp::error_code_list;
use crate::interp::{new_string, obj_bytes, Code, Interp};
use crate::obj::TclObj;

/// Register `array`.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"array", array_cmd);
    interp.register_builtin(b"::tcl::array::for", |i, a| qualified_member(i, a, "for"));
    interp.register_builtin(b"::tcl::array::anymore", |i, a| {
        qualified_member(i, a, "anymore")
    });
    interp.register_builtin(b"::tcl::array::default", |i, a| {
        qualified_member(i, a, "default")
    });
    interp.register_builtin(b"::tcl::array::donesearch", |i, a| {
        qualified_member(i, a, "donesearch")
    });
    interp.register_builtin(b"::tcl::array::exists", |i, a| {
        qualified_member(i, a, "exists")
    });
    interp.register_builtin(b"::tcl::array::get", |i, a| qualified_member(i, a, "get"));
    interp.register_builtin(b"::tcl::array::names", |i, a| {
        qualified_member(i, a, "names")
    });
    interp.register_builtin(b"::tcl::array::nextelement", |i, a| {
        qualified_member(i, a, "nextelement")
    });
    interp.register_builtin(b"::tcl::array::set", |i, a| qualified_member(i, a, "set"));
    interp.register_builtin(b"::tcl::array::size", |i, a| qualified_member(i, a, "size"));
    interp.register_builtin(b"::tcl::array::startsearch", |i, a| {
        qualified_member(i, a, "startsearch")
    });
    interp.register_builtin(b"::tcl::array::statistics", |i, a| {
        qualified_member(i, a, "statistics")
    });
    interp.register_builtin(b"::tcl::array::unset", |i, a| {
        qualified_member(i, a, "unset")
    });
}

/// This build's `array` subcommands, in the order the unknown-subcommand
/// message lists them. Their argument shapes and variable roles live in the
/// registry rather than a second runtime table.
const SUBCOMMANDS: &[&[u8]] = &[
    b"anymore",
    b"default",
    b"donesearch",
    b"exists",
    b"for",
    b"get",
    b"names",
    b"nextelement",
    b"set",
    b"size",
    b"startsearch",
    b"statistics",
    b"unset",
];

/// The subcommand names alone, for the shared ensemble scan and its miss
/// sentence — `array` is a `TclMakeEnsemble` command, so both belong to
/// `tcl_cmd_core::ensemble` (its enumeration keeps a comma before `or`).
/// `default` and `for` are Tcl 9 additions, so the scan and the sentence both
/// take the emulated release's slice of the table — under an 8.6 pin `array f`
/// must not reach `for`.
fn subcommand_names(interp: &Interp) -> &'static [&'static [u8]] {
    crate::environment::release_subcommands(
        interp.dialect_profile(),
        interp.runtime_version(),
        "array",
        SUBCOMMANDS,
    )
}

/// Resolve the selected member's sole array operand through the active
/// dialect's registry facts. The returned index addresses this command's
/// complete `argv`, preserving the caller's original Tcl object for trace
/// lookup and callback spelling.
fn array_trace_target_index(interp: &Interp, argv: &[*mut TclObj], sub: &[u8]) -> Option<usize> {
    let canonical = core::str::from_utf8(sub).ok()?;
    if array::traces_before_arity(interp.runtime_version()) {
        return argv.get(2).map(|_| 2);
    }
    let words: Vec<InvocationWord<'_>> = std::iter::once(InvocationWord::Literal(canonical))
        .chain(argv[2..].iter().map(|_| InvocationWord::Dynamic))
        .collect();
    let profile = interp.dialect_profile();
    let resolved = crate::environment::store_for_profile(profile)
        .resolve_structured_invocation(
            InvocationWords::structured(InvocationWord::Literal("array"), &words),
            Some(crate::environment::surface_point(profile)),
        )
        .resolved()?;
    if resolved.subcommand.resolved()?.canonical_name != canonical {
        return None;
    }
    resolved
        .facts()
        .sole_argument_index_for_roles(words.len(), &[ArgRole::VarRead, ArgRole::VarWrite])
        .and_then(|index| index.checked_add(1))
}

fn array_for_variables(interp: &mut Interp, argv: &[*mut TclObj]) -> Result<[Vec<u8>; 2], Code> {
    let varlist = obj_bytes(argv[2]);
    let variables = crate::parse::split_list(&varlist)
        .map_err(|error| interp.report_list_error(&varlist, error))?;
    variables.try_into().map_err(|_| {
        interp.error_with_code(b"must have two variable names", b"TCL SYNTAX array for")
    })
}

fn array_default_option(interp: &mut Interp, argv: &[*mut TclObj]) -> Result<&'static str, Code> {
    array::default_option(&obj_bytes(argv[2])).map_err(|error| interp.report_cmd_error(error))
}

pub(crate) fn array_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // Resolve the subcommand first — exact match, else a unique prefix — so
    // `array e a` reaches `exists` *and* fires its `array` trace under the
    // canonical name, as C does.
    let release = interp.runtime_version();
    let word = argv.get(1).map(|&word| obj_bytes(word));
    let invoked = String::from_utf8_lossy(&obj_bytes(argv[0])).into_owned();
    let names = subcommand_names(interp);
    let sub = match array::resolve_member(names, &invoked, word.as_deref(), argv.len() - 1, release)
    {
        Ok(index) => core::str::from_utf8(names[index]).expect("ASCII member names"),
        Err(error) => return interp.report_cmd_error(error),
    };
    let literal = interp
        .compiled_exception_words(argv)
        .filter(|literal| literal[1]);
    // `TclCompileEnsemble` invokes the implementation of a literal `default`
    // by its own name; the other members' counts are checked as it compiles.
    let invoked = if sub == "default" && literal.is_some() && matches!(argv.len(), 4 | 5) {
        "::tcl::array::default".to_owned()
    } else {
        format!("{invoked} {sub}")
    };
    let call = MemberCall {
        sub,
        invoked: &invoked,
        compiled: sub == "set" && compiles_set(interp, literal, argv, 2),
    };
    array_member(interp, argv, &call)
}

fn qualified_member(interp: &mut Interp, argv: &[*mut TclObj], sub: &'static str) -> Code {
    let invoked = String::from_utf8_lossy(&obj_bytes(argv[0])).into_owned();
    let literal = interp.compiled_exception_words(argv);
    let call = MemberCall {
        sub,
        invoked: &invoked,
        compiled: sub == "set" && compiles_set(interp, literal, argv, 1),
    };
    let mut args = Vec::with_capacity(argv.len() + 1);
    args.push(argv[0]);
    args.extend_from_slice(argv);
    array_member(interp, &args, &call)
}

/// Whether the release compiles this `array set`, whose operands start at
/// `first`, with the procedure body that holds it.
fn compiles_set(
    interp: &Interp,
    literal: Option<Vec<bool>>,
    argv: &[*mut TclObj],
    first: usize,
) -> bool {
    let Some(literal) = literal else {
        return false;
    };
    let texts: Vec<String> = argv[first..]
        .iter()
        .map(|&word| String::from_utf8_lossy(&obj_bytes(word)).into_owned())
        .collect();
    let words: Vec<CompileWord<'_>> = texts
        .iter()
        .zip(&literal[first..])
        .map(|(text, &literal)| CompileWord { text, literal })
        .collect();
    compiles_array_set(interp.runtime_version(), &words, interp.compiles_locals())
}

/// A resolved `array` member, as the script called it.
struct MemberCall<'a> {
    sub: &'static str,
    /// The command words an argument-count error prints.
    invoked: &'a str,
    /// Whether the release compiles this `array set`.
    compiled: bool,
}

fn array_member(interp: &mut Interp, argv: &[*mut TclObj], call: &MemberCall<'_>) -> Code {
    let sub = call.sub.as_bytes();
    let release = interp.runtime_version();
    let mut misuse = array::arity_error(call.sub, argv.len() - 2, release)
        .map(|operands| array::wrong_args(call.invoked, operands));
    if !array::traces_before_arity(release) {
        if let Some(error) = misuse.take() {
            return interp.report_cmd_error(error);
        }
    }
    let trace_target_index = array_trace_target_index(interp, argv, sub);
    let mut for_variables = None;
    let mut default_option = None;
    if let Some(index) = trace_target_index {
        // Every member validates its outer arity before `LocateArray`. Two
        // content checks also precede it in C: `array for` validates its
        // two-variable list and `array default` resolves its inner option.
        // The selected default option's narrower arity is intentionally later.
        match sub {
            b"for" => match array_for_variables(interp, argv) {
                Ok(variables) => for_variables = Some(variables),
                Err(code) => return code,
            },
            b"default" => match array_default_option(interp, argv) {
                Ok(option) => {
                    default_option = Some(option);
                    // The option checks its own count after the trace.
                    misuse = array::default_arity_error(option, argv.len() - 4)
                        .map(|operands| array::wrong_args(call.invoked, operands));
                }
                Err(code) => return code,
            },
            _ => {}
        }
        let Some(name_obj) = argv.get(index) else {
            return interp.set_error(b"array subcommand has incomplete registry metadata");
        };
        let name = obj_bytes(*name_obj);
        return interp.with_array_trace_target(&name, |interp, target| match misuse {
            Some(error) => interp.report_cmd_error(error),
            None => array_cmd_after_trace(
                interp,
                argv,
                call,
                for_variables,
                default_option,
                Some(target),
            ),
        });
    }
    match misuse {
        Some(error) => interp.report_cmd_error(error),
        None => array_cmd_after_trace(interp, argv, call, for_variables, default_option, None),
    }
}

fn array_cmd_after_trace(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    call: &MemberCall<'_>,
    for_variables: Option<[Vec<u8>; 2]>,
    default_option: Option<&'static str>,
    target: Option<&tcl_runtime_api::ArrayTarget>,
) -> Code {
    if let Some(result) = search::dispatch(
        interp,
        call.sub,
        &argv[2..],
        target,
        interp.runtime_version(),
    ) {
        return match result {
            Ok(value) => {
                interp.set_result(value);
                Code::Ok
            }
            Err(error) => interp.report_cmd_error(error),
        };
    }
    // The read-side + `unset` are the shared `tcl_cmd_core::array` core (over
    // this runtime's `VarStore`/`Frames`/`ValueOps`); a fresh-or-borrowed result
    // object is retained by `set_result`.
    if let Some(result) = array::dispatch_at::<_, _, crate::cmd_regex::AreEngine>(
        interp,
        call.sub,
        &argv[2..],
        target,
        interp.runtime_version(),
    ) {
        return match result {
            Ok(result) => {
                if let Some(miss) = result.read_miss {
                    interp.set_return_options(
                        tcl_runtime_api::completion_options::retained_array_read_options(
                            &miss,
                            <[u8]>::to_vec,
                        ),
                    );
                }
                interp.set_result(result.value);
                Code::Ok
            }
            Err(e) => interp.report_cmd_error(e),
        };
    }
    // Per-runtime: `set` (per-element write traces), `default` (TIP 508), `for`
    // (Family-B iteration), and the unknown-subcommand message.
    match call.sub {
        "set" => array_set(interp, argv, call.compiled),
        "for" => array_for(interp, argv, for_variables),
        "default" => array_default(interp, argv, default_option),
        other => unreachable!("array {other} belongs to the shared core"),
    }
}

/// `array default set|get|exists|unset arrayName ?value?` (TIP 508) — the array's
/// default value for reads of missing elements.
fn array_default(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    prepared_option: Option<&'static str>,
) -> Code {
    // argv: array default <subcmd> arrayName ?value?
    let sub = match prepared_option {
        Some(option) => option,
        None => match array_default_option(interp, argv) {
            Ok(option) => option,
            Err(code) => return code,
        },
    };
    let name = obj_bytes(argv[3]);
    match sub {
        "set" => {
            // A default is part of the array: setting one outside the
            // activation is a store confinement refuses.
            if interp.store_escapes(&name) {
                return interp.confined_store_error(&name);
            }
            set_default(interp, &name, argv[4])
        }
        "get" => {
            // Missing var or scalar both error (C: `!varPtr || undefined || !isArray`).
            if !interp.var_is_array(&name) {
                return not_array(interp, &name);
            }
            match interp.array_default(&name) {
                Some(o) => {
                    interp.set_result(o);
                    Code::Ok
                }
                None => {
                    interp.error_with_code(b"array has no default value", b"TCL READ ARRAY DEFAULT")
                }
            }
        }
        "exists" => {
            // An undefined variable has no default — not an error (C).
            if !interp.var_exists(&name) {
                interp.set_result_bytes(b"0");
            } else if !interp.var_is_array(&name) {
                return not_array(interp, &name);
            } else {
                interp.set_result_bytes(if interp.array_default(&name).is_some() {
                    b"1"
                } else {
                    b"0"
                });
            }
            Code::Ok
        }
        "unset" => {
            if interp.store_escapes(&name) {
                return interp.confined_store_error(&name);
            }
            // A missing variable is a silent no-op; a scalar errors (C).
            if interp.var_exists(&name) {
                if !interp.var_is_array(&name) {
                    return not_array(interp, &name);
                }
                interp.unset_array_default(&name);
            }
            interp.set_result_bytes(b"");
            Code::Ok
        }
        // Unreachable: `array_default_option` returns exactly these four.
        _ => unreachable!("closed array default option table"),
    }
}

/// `array for {key value} arrayName script` — iterate the array's elements,
/// binding the two variables and running `script` each time (C's `ArrayForNRCmd`
/// / `ArrayForLoopCallback`). A structural change to the array (an element added
/// or removed) during iteration is an error, matching the invalidated hash
/// search; changing an existing element's value is fine.
fn array_for(
    interp: &mut Interp,
    argv: &[*mut TclObj],
    prepared_variables: Option<[Vec<u8>; 2]>,
) -> Code {
    use tcl_runtime_api::completion_options::ControlOptionPolicy;

    let [kvar, vvar] = match prepared_variables {
        Some(variables) => variables,
        None => match array_for_variables(interp, argv) {
            Ok(variables) => variables,
            Err(code) => return code,
        },
    };
    let name = obj_bytes(argv[3]);
    if !interp.var_is_array(&name) {
        return not_array(interp, &name);
    }
    let body = argv[4];

    // Snapshot the element names; the iteration order is the snapshot order and a
    // change to the *set* of keys (not their values) aborts the loop.
    let snapshot = interp.array_names(&name).unwrap_or_default();
    let snapshot_set: std::collections::BTreeSet<Vec<u8>> = snapshot.iter().cloned().collect();
    let policy = ControlOptionPolicy::FRESH_SETTLED;
    interp.begin_control_options(policy);

    for idx in 0..=snapshot.len() {
        // Detect a structural change since the snapshot (C's search invalidation).
        let current: std::collections::BTreeSet<Vec<u8>> = interp
            .array_names(&name)
            .unwrap_or_default()
            .into_iter()
            .collect();
        if current != snapshot_set {
            return interp
                .error_with_code(b"array changed during iteration", b"TCL READ array for");
        }
        if idx == snapshot.len() {
            break;
        }
        interp.begin_control_options(policy);
        let key = &snapshot[idx];
        // Read the value through the trace-firing path (var-23.13 counts reads).
        if let Some(c) = interp.fire_read_trace(&name, Some(key)) {
            return c;
        }
        let Some(value) = interp.var_get_elem(&name, key) else {
            continue; // element became undefined mid-iteration
        };
        let ko = new_string(key);
        if let Err(e) = interp.var_set_named(&kvar, ko) {
            crate::interp::drop_fresh(ko);
            return crate::builtins::var_error(interp, &kvar, e);
        }
        // `value` is borrowed from the store; `var_set` retains it (no drop here).
        if let Err(e) = interp.var_set_named(&vvar, value) {
            return crate::builtins::var_error(interp, &vvar, e);
        }
        match interp.eval_compiled_control_body(body, false) {
            Code::Ok | Code::Continue => {}
            Code::Break => break,
            Code::Error => {
                interp.append_body_frame(b"array for");
                return Code::Error;
            }
            other => return other,
        }
    }
    interp.set_result_bytes(b"");
    interp.settle_control_options(policy, Code::Ok);
    Code::Ok
}

/// `array default set`, where nothing refuses the store.
fn set_default(interp: &mut Interp, name: &[u8], value: *mut TclObj) -> Code {
    // C makes the array of an element name before it refuses the name.
    let (base, key) = split_array_ref(name);
    let stored = if key.is_some() {
        interp.ensure_array(&base)
    } else {
        interp.set_array_default(name, value)
    };
    let (reason, code): (&[u8], _) = match (stored, key) {
        (Ok(()), None) => {
            interp.set_result_bytes(b"");
            return Code::Ok;
        }
        (Err(VarError::NoSuchNamespace), _) => (
            b"parent namespace doesn't exist",
            error_code_list(&[b"TCL", b"LOOKUP", b"VARNAME", &base]),
        ),
        (Ok(()), Some(_)) => (
            b"variable isn't array",
            error_code_list(&[b"TCL", b"LOOKUP", b"VARNAME", name]),
        ),
        (Err(_), Some(_)) => (
            b"variable isn't array",
            error_code_list(&[b"TCL", b"LOOKUP", b"VARNAME", &base]),
        ),
        (Err(_), None) => (b"variable isn't array", b"TCL WRITE ARRAY".to_vec()),
    };
    let message = [b"can't array default set \"", name, b"\": ", reason].concat();
    interp.error_with_code(&message, &code)
}

/// `"<name>" isn't an array`.
fn not_array(interp: &mut Interp, name: &[u8]) -> Code {
    let mut m = b"\"".to_vec();
    m.extend_from_slice(name);
    m.extend_from_slice(b"\" isn't an array");
    interp.error_with_code(&m, &error_code_list(&[b"TCL", b"LOOKUP", b"ARRAY", name]))
}

/// Make `name` an array. Confined stores refuse one outside the activation
/// before it is made. C names the element whose store fails, or the command
/// where it makes the array apart from any store.
fn make_array(interp: &mut Interp, name: &[u8], key: Option<&[u8]>) -> Result<(), Code> {
    if interp.store_escapes(name) {
        return Err(interp.confined_store_error(name));
    }
    interp.ensure_array(name).map_err(|error| match error {
        VarError::IsScalar | VarError::DetachedElement if key.is_some() => {
            interp.report_variable_miss(VarOp::Set, name, key, VarMiss::NotArray)
        }
        VarError::IsScalar | VarError::DetachedElement => {
            let mut m = b"can't array set \"".to_vec();
            m.extend_from_slice(name);
            m.extend_from_slice(b"\": variable isn't array");
            interp.error_with_code(&m, b"TCL WRITE ARRAY")
        }
        error => crate::builtins::var_error(interp, name, error),
    })
}

/// `array set arrayName {key value …}` — store each pair as an element.
fn array_set(interp: &mut Interp, argv: &[*mut TclObj], compiled: bool) -> Code {
    let name = obj_bytes(argv[2]);
    let linked = compiled && !obj_bytes(argv[3]).is_empty();
    if let Some((message, code)) =
        array::set_target_error_bytes(&name, linked, interp.runtime_version(), |base| {
            interp.parent_namespace_exists(base)
        })
    {
        return interp.error_with_code(&message, &code);
    }
    if compiled {
        if let Err(code) = make_array(interp, &name, None) {
            return code;
        }
    }
    // Read the *element objects* (not a re-split into fresh strings) so each
    // value keeps its `Tcl_Obj` identity through the array — C shares objs by
    // reference, and TIP 280 keys a literal's source location on that identity
    // (so a `-body {…}` stored via `array set` still evaluates as `type source`).
    let list = obj_bytes(argv[3]);
    let kvs = match crate::list::held_elements(argv[3]) {
        Ok(v) => v,
        Err(e) => return interp.report_list_error(&list, e),
    };
    if kvs.len() % 2 != 0 {
        return interp.report_cmd_error(tcl_cmd_core::CmdError::argument_format(
            "list must have an even number of elements",
        ));
    }
    // Ensure the array up front: `array set a {}` still materialises an empty
    // array, and the loop below never runs for it.
    let first = kvs.first().map(|key| obj_bytes(key.as_ptr()));
    if let Err(code) = make_array(interp, &name, first.as_deref()) {
        return code;
    }
    for pair in kvs.chunks_exact(2) {
        // `var_set_elem` retains the live value obj (no fresh allocation).
        let key = obj_bytes(pair[0].as_ptr());
        if let Err(e) = interp.var_set_elem(&name, &key, pair[1].as_ptr()) {
            // A refusal names the element whose write trace gave it.
            let mut place = name;
            if e == VarError::TraceError {
                place = [&place[..], b"(", &key, b")"].concat();
            }
            return crate::builtins::var_error(interp, &place, e);
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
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

    fn run(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?}",
            String::from_utf8_lossy(src)
        );
        i.result_bytes()
    }

    /// `array` is a `TclMakeEnsemble` command, so its scan and
    /// miss sentence belong to `tcl_cmd_core::ensemble`, rather than an exact
    /// match against a hand-joined list. Resolving first also means `array e
    /// a` fires the variable's `array` trace under the canonical name.
    /// `array default`'s own word is a `Tcl_GetIndexFromObj(…, "option", 0)`
    /// table in *C table* order, not alphabetical.
    ///
    /// tclsh 9.0.4 (the verdicts, not this runtime's shortened list):
    ///   array e a          -> 1        ;  array ex a -> 1
    ///   array s a          -> unknown or ambiguous subcommand "s": must be …
    ///   array default {} a -> ambiguous option "": must be get, set, exists, or unset
    ///   array default x a  -> bad option "x": must be get, set, exists, or unset
    ///   array default e a  -> 0        ;  array default ex a -> 0
    #[test]
    fn array_ensemble_and_default_option_resolve_like_tclsh() {
        const MUST: &str = "must be anymore, default, donesearch, exists, for, get, names, nextelement, set, size, startsearch, statistics, or unset";
        const DEFAULT_MUST: &str = "must be get, set, exists, or unset";
        leak_free(|i| {
            let err_of = |i: &mut Interp, src: &[u8]| {
                assert_eq!(i.eval_str(src), Code::Error, "expected an error");
                String::from_utf8_lossy(&i.result_bytes()).into_owned()
            };
            run(i, b"array set a {x 1}");
            assert_eq!(run(i, b"array e a"), b"1");
            assert_eq!(run(i, b"array ex a"), b"1");
            assert_eq!(run(i, b"array na a"), b"x");
            assert_eq!(
                err_of(i, b"array s a"),
                format!("unknown or ambiguous subcommand \"s\": {MUST}")
            );
            assert_eq!(
                err_of(i, b"array n a"),
                format!("unknown or ambiguous subcommand \"n\": {MUST}")
            );
            assert_eq!(
                err_of(i, b"array {} a"),
                format!("unknown or ambiguous subcommand \"\": {MUST}")
            );
            // `array default`'s own table.
            assert_eq!(
                err_of(i, b"array default {} a"),
                format!("ambiguous option \"\": {DEFAULT_MUST}")
            );
            assert_eq!(
                err_of(i, b"array default x a"),
                format!("bad option \"x\": {DEFAULT_MUST}")
            );
            assert_eq!(run(i, b"array default e a"), b"0");
            assert_eq!(run(i, b"array default ex a"), b"0");
            i.eval_str(b"unset a");
        });
    }

    #[test]
    fn array_set_get_names_size() {
        leak_free(|i| {
            assert_eq!(run(i, b"array exists a"), b"0");
            run(i, b"array set a {x 1 y 2 z 3}");
            assert_eq!(run(i, b"array exists a"), b"1");
            assert_eq!(run(i, b"array size a"), b"3");
            assert_eq!(run(i, b"array names a"), b"x y z"); // sorted (BTreeMap)
            assert_eq!(run(i, b"array names a {[xy]}"), b"x y");
            assert_eq!(run(i, b"set a(y)"), b"2");
            // array get is a flat key/value list (sorted by key).
            assert_eq!(run(i, b"array get a"), b"x 1 y 2 z 3");
            i.eval_str(b"unset a");
        });
    }

    #[test]
    fn array_get_preserves_parentheses_in_the_array_base() {
        leak_free(|i| {
            for name in [b"z(b".as_slice(), b"z)b", b"z(b)c"] {
                let mut script = b"array set {".to_vec();
                script.extend_from_slice(name);
                script.extend_from_slice(b"} {a 1 b 2}; array get {");
                script.extend_from_slice(name);
                script.push(b'}');
                assert_eq!(run(i, &script), b"a 1 b 2", "base {name:?}");
            }
        });
    }

    #[test]
    fn array_unset() {
        leak_free(|i| {
            run(i, b"array set a {x 1 y 2 z 3}");
            run(i, b"array unset a y");
            assert_eq!(run(i, b"array names a"), b"x z");
            run(i, b"array unset a"); // whole array
            assert_eq!(run(i, b"array exists a"), b"0");
        });
    }

    #[test]
    fn whole_array_unset_preserves_constant_error_identity() {
        leak_free(|i| {
            run(i, b"array set a {x 1}");
            i.mark_constant(b"a");

            assert_eq!(i.eval_str(b"array unset a"), Code::Error);
            let message = i.result_bytes();
            assert_eq!(message, br#"can't unset "a": variable is a constant"#);
            // An outermost `eval_str` publishes the live exception state to
            // Tcl's compatibility globals before it returns.
            assert_eq!(run(i, b"set ::errorCode"), b"TCL UNSET CONST");
            assert!(i.array_names(b"a").is_some());
        });
    }
}
