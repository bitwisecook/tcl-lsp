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
//! frame, and conditions as Tcl expressions, on the explicit activation stack
//! ([`Control`]). Semantics pinned against tclsh 9.0.

use tcl_runtime_api::{Code, Completion};

use crate::cmd_frames::ScriptFrame;
use crate::command::err_with_code;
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

/// The next step of a control command's activation.
pub(crate) enum ControlStep {
    /// Evaluate a condition; the step after it takes its value.
    Test(Value),
    /// Run a body as a transparent script in the current frame; the step after
    /// it takes its whole completion.
    Body(Value, ScriptFrame),
    /// Run a word's command substitution, which starts on the given line; the
    /// step after it takes its whole completion.
    Substitute(String, Option<u32>),
    Done(Completion<Value>),
}

/// An `if`, `while` or `for` run as a command, or a compiled word that mixes
/// text with command substitutions. Its activation holds no bytecode: it pushes
/// each condition, body and substitution as an activation of its own, which can
/// suspend.
pub(crate) enum Control {
    If(If),
    While(While),
    For(Box<For>),
    Word(crate::subst::Word),
}

impl Control {
    pub(crate) fn start(&mut self, vm: &mut Vm) -> ControlStep {
        match self {
            Self::If(command) => command.clause(vm),
            Self::While(command) => command.test(vm),
            Self::For(command) => command.run(0),
            Self::Word(word) => word.step(vm),
        }
    }

    /// Continue with what the last step completed with.
    pub(crate) fn resume(&mut self, vm: &mut Vm, c: Completion<Value>) -> ControlStep {
        match self {
            Self::If(command) => command.resume(vm, c),
            Self::While(command) => command.resume(vm, c),
            Self::For(command) => command.resume(vm, c),
            Self::Word(word) => word.resume(vm, c),
        }
    }
}

/// The truth of a condition that completed with `c`; its error otherwise.
/// The truth of a condition's completion. A command the release does not
/// compile takes the expression's value first, which NaN is not.
fn truth(compiled: bool, c: Completion<Value>) -> Result<bool, Completion<Value>> {
    if c.code != Code::Ok {
        return Err(c);
    }
    let value = if compiled {
        Ok(c.result)
    } else {
        crate::expr::cvt_to_numeric(c.result)
    };
    value
        .and_then(|value| value.as_bool())
        .map_err(crate::command::completion_from_tcl_error)
}

/// Leave `command` for the command running now to push.
fn run_control(vm: &mut Vm, command: Control) -> Completion<Value> {
    vm.defer_control(command);
    ok(Value::empty())
}

/// An error leaving a loop's test or body. A loop the release compiles runs
/// them inline, so the command that failed in them is the one logged and the
/// loop adds no frame of its own ([`Vm::error_is_body_fault`] aside). `word` is
/// the loop's word that failed and how many it has: the error's line counts from
/// where that word starts.
fn loop_error(
    vm: &mut Vm,
    compiled: bool,
    c: Completion<Value>,
    word: (usize, usize),
) -> Completion<Value> {
    if compiled && c.code == Code::Error && !vm.error_is_body_fault() {
        vm.offset_error_line(word.0, word.1);
        vm.mark_error_logged();
    }
    c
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
    let compiled = vm.pending.release_compiled.take().is_some();
    let called = vm.invoked_name().unwrap_or("if").to_owned();
    run_control(
        vm,
        Control::If(If {
            words: args.to_vec(),
            index: 0,
            clause: called,
            then_body: None,
            compiled,
            running: None,
        }),
    )
}

pub(crate) struct If {
    words: Vec<Value>,
    /// The next word to read.
    index: usize,
    /// The keyword before the expected expression — for the "no expression"
    /// error.
    clause: String,
    /// The body of the first true condition, recorded but **not executed**
    /// until the whole grammar validates (C's `thenScriptIndex`): a matched
    /// branch still rejects malformed trailing clauses, and later conditions
    /// are not evaluated (their side effects are skipped).
    then_body: Option<usize>,
    compiled: bool,
    /// The body that runs.
    running: Option<usize>,
}

impl If {
    fn word_is(&self, index: usize, text: &str) -> bool {
        self.words
            .get(index)
            .is_some_and(|word| &*word.to_str() == text)
    }

    fn clause(&mut self, vm: &Vm) -> ControlStep {
        loop {
            let Some(condition) = self.words.get(self.index).cloned() else {
                return ControlStep::Done(err(format!(
                    "wrong # args: no expression after \"{}\" argument",
                    self.clause
                )));
            };
            self.index += 1;
            if self.then_body.is_none() {
                return ControlStep::Test(condition);
            }
            if let Err(refused) = self.find_body() {
                return ControlStep::Done(refused);
            }
            if !self.next_clause() {
                return self.body(vm);
            }
        }
    }

    /// Step from a condition, which C evaluates first, to the clause's body.
    fn find_body(&mut self) -> Result<(), Completion<Value>> {
        if self.word_is(self.index, "then") {
            self.index += 1;
        }
        if self.index >= self.words.len() {
            return Err(no_script_following(&self.words[self.index - 1].to_str()));
        }
        Ok(())
    }

    /// Step past a clause's body; whether another condition follows.
    fn next_clause(&mut self) -> bool {
        self.index += 1;
        if self.word_is(self.index, "elseif") {
            self.index += 1;
            "elseif".clone_into(&mut self.clause);
            return true;
        }
        false
    }

    /// Past the `elseif` chain: an optional `else` then exactly one body, or a
    /// single bare implicit-else body. Anything else is "extra words".
    fn body(&mut self, vm: &Vm) -> ControlStep {
        if self.word_is(self.index, "else") {
            self.index += 1;
            if self.index >= self.words.len() {
                return ControlStep::Done(no_script_following("else"));
            }
        }
        if self.index + 1 < self.words.len() {
            return ControlStep::Done(err(
                "wrong # args: extra words after \"else\" clause in \"if\" command",
            ));
        }
        let word = self.then_body.unwrap_or(self.index);
        self.running = Some(word);
        match self.words.get(word) {
            Some(body) => {
                let frame = vm.command_body_frame(&self.words, word, self.compiled);
                ControlStep::Body(body.clone(), frame)
            }
            None => ControlStep::Done(ok(Value::empty())),
        }
    }

    fn resume(&mut self, vm: &mut Vm, c: Completion<Value>) -> ControlStep {
        let words = self.words.len() + 1;
        if let Some(body) = self.running {
            let at = (body + 1, words);
            return ControlStep::Done(loop_error(vm, self.compiled, c, at));
        }
        match truth(self.compiled, c) {
            Ok(holds) => {
                if let Err(refused) = self.find_body() {
                    return ControlStep::Done(refused);
                }
                if holds {
                    self.then_body = Some(self.index);
                }
            }
            Err(c) => {
                let at = (self.index, words);
                return ControlStep::Done(loop_error(vm, self.compiled, c, at));
            }
        }
        if self.next_clause() {
            self.clause(vm)
        } else {
            self.body(vm)
        }
    }
}

// while

/// `while test body`.
fn cmd_while(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let compiled = vm.pending.release_compiled.take().is_some();
    let [test, body] = args else {
        return err("wrong # args: should be \"while test command\"");
    };
    let frame = vm.command_body_frame(args, 1, compiled);
    run_control(
        vm,
        Control::While(While {
            frame,
            condition: test.clone(),
            body: body.clone(),
            compiled,
            testing: true,
        }),
    )
}

pub(crate) struct While {
    condition: Value,
    body: Value,
    /// Where `info frame` places the body.
    frame: ScriptFrame,
    compiled: bool,
    testing: bool,
}

impl While {
    fn test(&mut self, vm: &mut Vm) -> ControlStep {
        self.testing = true;
        vm.limit_check_tick().map_or_else(
            || ControlStep::Test(self.condition.clone()),
            ControlStep::Done,
        )
    }

    fn resume(&mut self, vm: &mut Vm, c: Completion<Value>) -> ControlStep {
        if self.testing {
            return match truth(self.compiled, c) {
                Ok(true) => {
                    self.testing = false;
                    ControlStep::Body(self.body.clone(), self.frame.clone())
                }
                Ok(false) => ControlStep::Done(ok(Value::empty())),
                Err(c) => ControlStep::Done(loop_error(vm, self.compiled, c, (1, 3))),
            };
        }
        match c.code {
            Code::Ok | Code::Continue => self.test(vm),
            Code::Break => ControlStep::Done(ok(Value::empty())),
            Code::Error if self.compiled => {
                ControlStep::Done(loop_error(vm, self.compiled, c, (2, 3)))
            }
            Code::Error => {
                // The uncompiled `while` adds a `("while" body line N)` frame.
                vm.append_body_frame("while");
                ControlStep::Done(c)
            }
            _ => ControlStep::Done(c), // return / Other propagate
        }
    }
}

// for

/// `for start test next body`.
fn cmd_for(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release_compiled = vm.pending.release_compiled.take();
    let compiled = release_compiled.is_some();
    let evaluates_start = release_compiled.is_some_and(|compiled| compiled.script_word.is_some());
    let [start, test, next, body] = args else {
        return err("wrong # args: should be \"for start test next command\"");
    };
    let frames = [0, 2, 3].map(|word| vm.command_body_frame(args, word, compiled));
    run_control(
        vm,
        Control::For(Box::new(For {
            frames,
            words: [start.clone(), test.clone(), next.clone(), body.clone()],
            running: 0,
            compiled,
            evaluates_start,
        })),
    )
}

pub(crate) struct For {
    words: [Value; 4],
    /// Where `info frame` places the first, `next` and body scripts.
    frames: [ScriptFrame; 3],
    /// The word whose completion is awaited.
    running: usize,
    compiled: bool,
    /// Whether the compiled command evaluates a substituted first script, as
    /// `INST_EVAL_STK` does, after which the command logs itself.
    evaluates_start: bool,
}

impl For {
    fn test(&mut self, vm: &mut Vm) -> ControlStep {
        self.running = 1;
        vm.limit_check_tick().map_or_else(
            || ControlStep::Test(self.words[1].clone()),
            ControlStep::Done,
        )
    }

    fn run(&mut self, word: usize) -> ControlStep {
        self.running = word;
        let frame = self.frames[word.saturating_sub(1)].clone();
        ControlStep::Body(self.words[word].clone(), frame)
    }

    fn resume(&mut self, vm: &mut Vm, c: Completion<Value>) -> ControlStep {
        let compiled = self.compiled;
        let done = match (self.running, c.code) {
            (0, Code::Ok) => return self.test(vm),
            (0, Code::Error) if self.evaluates_start => c,
            (0, _) => clause_error(vm, compiled, c, "\"for\" initial command", 1),
            (1, _) => match truth(self.compiled, c) {
                Ok(true) => return self.run(3),
                Ok(false) => ok(Value::empty()),
                Err(c) => loop_error(vm, compiled, c, (2, 5)),
            },
            // `continue` still runs `next`
            (3, Code::Ok | Code::Continue) => return self.run(2),
            (3, Code::Break) => ok(Value::empty()),
            (3, Code::Error) if compiled => loop_error(vm, compiled, c, (4, 5)),
            (3, Code::Error) => {
                vm.append_body_frame("for");
                c
            }
            (3, _) => c,
            (_, Code::Ok) => return self.test(vm),
            // A `break` in the step clause ends the loop cleanly (C's
            // `Tcl_ForObjCmd`: `case TCL_BREAK: result = TCL_OK`).
            (_, Code::Break) => ok(Value::empty()),
            _ => clause_error(vm, compiled, c, "\"for\" loop-end command", 3),
        };
        ControlStep::Done(done)
    }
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

    let (script, fatal_tail) = match crate::cmd_dict::prepare_body(vm, &body) {
        Ok(prepared) => prepared,
        Err(c) => return c,
    };
    let location = vm
        .command_body_origin(args, args.len() - 1, compiled)
        .into();
    vm.pending.each_loop = Some(crate::exec::EachLoopReq {
        name,
        mode,
        groups,
        iterations,
        body: script,
        fatal_tail,
        invocation: None,
        compiled,
        location,
    });
    ok(Value::empty())
}
