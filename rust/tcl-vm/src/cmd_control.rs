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

//! Control-flow *fallback* commands — `if` / `while` / `for` / `foreach` /
//! `lmap`.
//!
//! The VM compiles these inline for the static, literal forms; this module
//! supplies the **runtime command** forms the codegen falls back to when a
//! construct cannot be inlined — a computed command name (`set z if; $z …`), a
//! dynamic/computed body, or a malformed-grammar barrier. Without them the VM
//! reports `invalid command name "if"` for every such case (the bulk of the
//! `if`/`while` tcltest gap vs. the tree-walking `runtime/rust`).
//!
//! They mirror C's `Tcl_IfObjCmd`/`Tcl_WhileObjCmd`/`Tcl_ForObjCmd` /
//! `EachloopCmd` and `runtime/rust`'s `cmd_control.rs`, evaluating bodies as
//! transparent scripts (`break`/`continue`/`return` propagate) in the current
//! frame via [`Vm::eval_source`], and conditions as Tcl expressions via
//! [`Vm::eval_expr`]. Semantics pinned against tclsh 9.0.

use tcl_runtime_api::{Code, Completion};

use crate::command::{completion_from_tcl_error, err_with_code};
use crate::exec::EachLoopMode;
use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("if", cmd_if);
    vm.register("while", cmd_while);
    vm.register("for", cmd_for);
    vm.register("foreach", cmd_foreach);
    vm.register("lmap", cmd_lmap);
    vm.register("lfilter", cmd_lfilter);
}

/// Evaluate a Tcl expression to a boolean (the `if`/`while`/`for` condition).
/// An expression error — or a non-boolean result — surfaces as an `Err`
/// completion that the caller propagates.
fn cond_bool(vm: &mut Vm, cond: &Value) -> Result<bool, Completion<Value>> {
    vm.set_error_line(1);
    match vm.eval_expr(&cond.to_str()) {
        Ok(v) => v.as_bool().map_err(|e| err(e.message)),
        Err(e) => Err(completion_from_tcl_error(e)),
    }
}

/// An error leaving a loop's test or body. A loop the release compiles runs
/// them inline, so the command that failed in them is the one logged and the
/// loop adds no frame of its own. `word` is the loop's word that failed and
/// how many it has: the error's line counts from where that word starts.
fn loop_error(
    vm: &mut Vm,
    compiled: bool,
    c: Completion<Value>,
    word: (usize, usize),
) -> Completion<Value> {
    if compiled && c.code == Code::Error {
        vm.offset_error_line(word.0, word.1);
        vm.mark_error_logged();
    }
    c
}

/// Evaluate a body as a transparent script in the current frame. The full
/// completion is returned so the caller can act on `break`/`continue`/`return`.
///
/// Native-stack safety net — see `interp::CONTROL_FALLBACK_DEPTH_LIMIT`'s
/// doc comment. Every runtime-fallback body in this module
/// (`if`/`while`/`for`/`foreach`/`lmap`) funnels through here, so guarding
/// this one entry point covers all of them.
fn eval_body(vm: &mut Vm, body: &Value) -> Completion<Value> {
    if let Err(c) = vm.enter_control_fallback() {
        return c;
    }
    let evaluation = vm.script_evaluation(std::slice::from_ref(body));
    let result = match vm.eval_source_as(&body.to_str(), evaluation) {
        Ok(c) => c,
        Err(e) => completion_from_tcl_error(e),
    };
    vm.exit_control_fallback();
    result
}

/// `wrong # args: no script following "<token>" argument` (C's `missingScript`).
fn no_script_following(token: &str) -> Completion<Value> {
    err(format!(
        "wrong # args: no script following \"{token}\" argument"
    ))
}

// if

/// `if expr1 ?then? body1 elseif expr2 ?then? body2 ... ?else? ?bodyN?`.
fn cmd_if(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let objc = args.len();
    let mut i = 0;
    // The body of the first true condition, recorded but **not executed** until
    // the whole grammar validates (C's `thenScriptIndex`): a matched branch
    // still rejects malformed trailing clauses, and later conditions are not
    // evaluated (their side effects are skipped).
    let mut then_body: Option<Value> = None;
    // The keyword before the expected expression — for the "no expression" error.
    let mut clause = "if";

    loop {
        if i >= objc {
            return err(format!(
                "wrong # args: no expression after \"{clause}\" argument"
            ));
        }
        let cond = args[i].clone();
        i += 1;
        if i < objc && &*args[i].to_str() == "then" {
            i += 1;
        }
        if i >= objc {
            return no_script_following(&args[i - 1].to_str());
        }
        if then_body.is_none() {
            match cond_bool(vm, &cond) {
                Ok(true) => then_body = Some(args[i].clone()),
                Ok(false) => {}
                Err(c) => return c,
            }
        }
        i += 1; // consume the body
        if i >= objc {
            break; // no further clauses
        }
        if &*args[i].to_str() == "elseif" {
            i += 1;
            clause = "elseif";
            continue;
        }
        break;
    }

    // Past the `elseif` chain: an optional `else` then exactly one body, or a
    // single bare implicit-else body. Anything else is "extra words".
    if i < objc && &*args[i].to_str() == "else" {
        i += 1;
        if i >= objc {
            return no_script_following("else");
        }
    }
    if i + 1 < objc {
        return err("wrong # args: extra words after \"else\" clause in \"if\" command");
    }

    match then_body {
        Some(body) => eval_body(vm, &body),
        None if i < objc => eval_body(vm, &args[i]),
        None => ok(Value::empty()),
    }
}

// while

/// `while test body`.
fn cmd_while(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    if args.len() != 2 {
        return err("wrong # args: should be \"while test command\"");
    }
    let cond = args[0].clone();
    let body = args[1].clone();
    loop {
        if let Some(c) = vm.limit_check_tick() {
            return c;
        }
        match cond_bool(vm, &cond) {
            Ok(true) => {}
            Ok(false) => break,
            Err(c) => return loop_error(vm, compiled, c, (1, 3)),
        }
        let c = eval_body(vm, &body);
        match c.code {
            Code::Ok | Code::Continue => {}
            Code::Break => break,
            Code::Error if compiled => return loop_error(vm, compiled, c, (2, 3)),
            Code::Error => {
                // The uncompiled `while` adds a `("while" body line N)` frame.
                vm.append_body_frame("while");
                return c;
            }
            _ => return c, // return / Other propagate
        }
    }
    ok(Value::empty())
}

// for

/// `for start test next body`.
fn cmd_for(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    if args.len() != 4 {
        return err("wrong # args: should be \"for start test next command\"");
    }
    let (init, cond, next, body) = (
        args[0].clone(),
        args[1].clone(),
        args[2].clone(),
        args[3].clone(),
    );
    let c = eval_body(vm, &init);
    if c.code != Code::Ok {
        return clause_error(vm, compiled, c, "\"for\" initial command", 1);
    }
    loop {
        if let Some(c) = vm.limit_check_tick() {
            return c;
        }
        match cond_bool(vm, &cond) {
            Ok(true) => {}
            Ok(false) => break,
            Err(c) => return loop_error(vm, compiled, c, (2, 5)),
        }
        let c = eval_body(vm, &body);
        match c.code {
            Code::Ok | Code::Continue => {} // `continue` still runs `next`
            Code::Break => break,
            Code::Error if compiled => return loop_error(vm, compiled, c, (4, 5)),
            Code::Error => {
                vm.append_body_frame("for");
                return c;
            }
            _ => return c,
        }
        let c = eval_body(vm, &next);
        match c.code {
            Code::Ok => {}
            // A `break` in the step clause ends the loop cleanly (C's
            // `Tcl_ForObjCmd`: `case TCL_BREAK: result = TCL_OK`).
            Code::Break => break,
            _ => return clause_error(vm, compiled, c, "\"for\" loop-end command", 3),
        }
    }
    ok(Value::empty())
}

/// A `for` clause's error: the command the release runs adds the clause's
/// frame, and one it compiled logs nothing.
fn clause_error(
    vm: &mut Vm,
    compiled: bool,
    c: Completion<Value>,
    frame: &str,
    word: usize,
) -> Completion<Value> {
    if c.code == Code::Error && !compiled {
        vm.append_frame_text(frame);
        return c;
    }
    loop_error(vm, compiled, c, (word, 5))
}

// foreach / lmap

/// `foreach varList list ?varList list ...? body`.
fn cmd_foreach(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    each_loop(vm, args, EachLoopMode::Plain)
}

/// `lmap varList list ?varList list ...? body` — `foreach` that collects each
/// (non-`continue`) body result into a list and returns it.
fn cmd_lmap(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    each_loop(vm, args, EachLoopMode::Map)
}

/// `lfilter varList list ?varList list ...? body` keeps the first value
/// bound in each iteration whose body result is true.
fn cmd_lfilter(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    each_loop(vm, args, EachLoopMode::Filter)
}

/// Validate the loop arguments and defer the body to the explicit activation
/// stack so it can suspend and resume when a coroutine yields.
fn each_loop(vm: &mut Vm, args: &[Value], mode: EachLoopMode) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    let name = match mode {
        EachLoopMode::Plain => "foreach",
        EachLoopMode::Map => "lmap",
        EachLoopMode::Filter => "lfilter",
        EachLoopMode::DictFor => "dict for",
        EachLoopMode::DictMap => "dict map",
    };
    // (name-stripped) N×(varlist, list) pairs + body ⇒ an odd arg count ≥ 3.
    if args.len() < 3 || args.len() % 2 != 1 {
        let message =
            format!("wrong # args: should be \"{name} varList list ?varList list ...? command\"");
        return if mode == EachLoopMode::Filter {
            err_with_code(message, "TCL WRONGARGS")
        } else {
            err(message)
        };
    }
    let body = args[args.len() - 1].clone();

    // Parse each group's variable names + values; track the iteration count.
    let mut groups: Vec<crate::exec::EachLoopGroup> = Vec::new();
    let mut iterations = 0usize;
    for pair in args[..args.len() - 1].as_chunks::<2>().0 {
        let vars: Vec<String> = match pair[0].as_list() {
            Ok(v) => v.iter().map(|n| n.to_str().to_string()).collect(),
            Err(e) => return err(e.message),
        };
        if vars.is_empty() {
            let message = format!("{name} varlist is empty");
            return if mode == EachLoopMode::Filter {
                err_with_code(message, "TCL OPERATION LFILTER NEEDVARS")
            } else {
                err(message)
            };
        }
        let values: Vec<Value> = match pair[1].as_list() {
            Ok(v) => (*v).clone(),
            Err(e) => return err(e.message),
        };
        iterations = iterations.max(values.len().div_ceil(vars.len()));
        groups.push(crate::exec::EachLoopGroup { vars, values });
    }
    if mode == EachLoopMode::Filter && iterations == 0 {
        return ok(Value::list(Vec::new()));
    }

    // Unlike `eval_body`'s other callers in this module, the loop body no
    // longer runs via a nested nested-drive nested-native re-entry (it is
    // deferred to the explicit stack below), so it does not need
    // `enter_control_fallback`'s native-stack recursion guard — matching
    // `eval`/`uplevel`'s own pending deferral, which likewise has none.
    let evaluation = vm.script_evaluation(std::slice::from_ref(&body));
    let script = match vm.compile_script_cached_as(&body.to_str(), evaluation) {
        Ok(script) => script,
        Err(e) => return err(e.message),
    };
    vm.pending.each_loop = Some(crate::exec::EachLoopReq {
        name,
        mode,
        groups,
        iterations,
        body: script,
        fatal_tail: None,
        invocation: None,
        compiled,
    });
    ok(Value::empty())
}
